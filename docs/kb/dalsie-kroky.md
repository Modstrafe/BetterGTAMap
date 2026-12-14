# Ďalšie kroky

Stav k 14. 12. 2026 ráno.

**Čo funguje a bolo videné v hre:** mód sa načíta a nič vlastné na obrazovke nemá. Jeho priestory sú inzeráty v appke hry Real Estate, s vlastným obrázkom, názvom, cenou a miestom. Hárok hry ponúkne Buy, Set Destination a View on Map. Buy vezme cenu z vrecka, zapíše vlastníctvo a postaví na mieste predmety; po reštarte hry ich mód postaví znova. Set Destination hráča na miesto presunie. (F-0032, F-0033, F-0034, F-0036.)

**Editor a mapa (14. 12.):** mód zmeral tvar celej mapy hry (9 762 dlaždíc, F-0042) a editor `VodkaEdit` ju ukazuje v 3D. Živý náhľad, presun miesta na bod mapy a „Go there“ prešli z okna editora proti bežiacej hre. Mapa sú len výšky: terén a budovy ako kvádre, bez textúr a interiérov.

**Čo mód nevie:** autá, klenoty a iné obchody v hre vidno nie je a kúpiť sa nedajú.

Kroky sú v poradí, v akom dávajú zmysel; každý končí niečím, čo sa dá odškrtnúť.

## 1. Dokončiť overenie editora a živého náhľadu

Behy 14 až 16 (13. 12. 2026) overili v hre súbory priestorov, kópiu savov, odmietnutie bez peňazí, živý náhľad zo súboru a otočenie predmetu (F-0038, F-0039). Ostáva:

- **Editor a hra naraz, človekom.** 14. 12. prešlo okno editora ovládané skriptom so skutočnou myšou a klávesmi (F-0042): Live preview, výber a posun predmetu klávesmi, „Go there“, „Top view“, „Move place here“, tlačidlá skenu. Ostáva: ťahanie predmetu myšou, pridanie predmetu z knižnice, uloženie a šablóny, a hlavne človek, ktorý v tom naozaj pracuje.
- **Hráč po dlhom skene nereagoval** (F-0043): príčina neznáma, krátkym skenom sa nezopakovalo. Mód má kontrolu pristátia; po skene celej mapy hru spustiť znova. Treba zistiť, čo hráča drží.
- **Miesto uložené v editore sa v Real Estate objaví až po štarte hry.** Mód číta `premises\*.json` len pri štarte; načítanie za behu by ušetrilo reštart.
- **Malé ostrovy.** Sken dopĺňa dlaždice len od zeme; ostrov ďalej než jednu dlaždicu od najbližšej zeme mohol vypadnúť. Porovnať prehľad v editore s mapou hry.
- **Druhé potvrdenie po reštarte** pre živý náhľad a otočenie (pravidlo dvoch overení): zatiaľ videné v jednom behu každé.
- **Otočenie pri kúpenom priestore.** V hre sa otáčalo cez pokusný modul a cez živý náhľad; kúpený priestor s predmetom, ktorý má `heading` iný než 0, ešte nie.
- **Hlásenie hráčovi, keď nemá dosť peňazí.** Teraz sa hárok len zavrie (F-0038).
- **Neznámy model** drží úlohu skriptu pripnutú do konca hry; treba ju pustiť alebo model overiť skôr.
- **Čítač archívov** (D-022): hlavičky čítať vie. Krok s kľúčom z herného programu automatická kontrola v tejto relácii dvakrát zamietla, takže sa nespustil a neobchádza sa. Kód pre tabuľku obsahu je v `editor\gamefiles`, skúšaný len na vymyslených dátach; príkaz `--toc` je vypnutý. Ako ďalej, rozhodne človek, ktorý prácu zadáva.
- Hotovo, keď: prvé tri body sú zapísané ako OVERENÉ.

## 2. Drobné chyby v appke

- Hlavička „7 Properties Available“ nepočíta inzeráty módu.
- Druhý riadok inzerátu je spoločný text hry („1 Parking Spot“).
- Vlastnený inzerát má prázdny riadok ceny; chceme „Owned“. Príkaz `text` vlastné hashe nepozná (F-0032), treba nájsť iný spôsob, ako dostať vlastný text do zabaleného textu.
- Mód je pripravený až 2,5 až 3 minúty po štarte: dva háčiky čakajú, kým hra načítava (F-0036).
- Predmety sa nedajú zmazať z iného skriptu, než ktorý ich vyrobil (F-0033). Pri výmene módu za behu preto ostávajú staré predmety do reštartu hry.
- Hotovo, keď: inzerát módu sa od herného líši len obsahom.

## 3. Čo vie hra dať editoru bez archívov

Rešerš ([docs/research/editor-map-vehicles-doors.md](../research/editor-map-vehicles-doors.md)) našla verejné mená príkazov, ktoré by editoru dali presné údaje z bežiacej hry. Žiadny z nich sme v hre neskúšali; pred prvým volaním treba počet argumentov z verejnej databázy a adresu obsluhy v našom builde.

| Čo by to dalo | Príkaz | Najmenší pokus |
|---|---|---|
| bod vybraný na mape hry | `IS_WAYPOINT_ACTIVE`, `_GET_WAYPOINT_COORDS` | nastaviť cieľ na mape, prečítať ho, presunúť sa tam a porovnať s polohou |
| výška zeme | `GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD` | na mieste hráča má vyjsť poloha postavy mínus asi 1,0 m |
| rozmery predmetu | `GET_MODEL_DIMENSIONS` | nemocničné lehátko `prop_am_gurney_01a` má mať okolo 2 m |
| otočenie a ukotvenie predmetu | `SET_ENTITY_ROTATION`, `FREEZE_ENTITY_POSITION` | otočiť jeden predmet a prečítať späť |
| či je bod vnútri budovy | `GET_INTERIOR_AT_COORDS` | raz vonku, raz v obchode |
| značka na mape | `BLIP_ADD_FOR_COORDS` | chýba platný štýl značky |

- Otočenie je prvé na rade: editor smer predmetu ukladá, mód ho ešte nepoužíva.
- Výška zeme odstráni ručné dolaďovanie výšok na svahu.
- Hotovo, keď: `heading` predmetu v hre platí a editor vie prevziať výšku zeme.

## 4. Dom, v ktorom sa dá bývať

Požiadavka: plnohodnotný dom má aspoň posteľ a základ kuchyne.

- Overených modelov je 18 a posteľ ani kuchyňa medzi nimi nie sú (F-0033). Treba vyskúšať ďalšie názvy z verejného zoznamu, po jednom, v hre.
- Interiéry: príkazy na interiér majú verejné mená, zoznam budov, do ktorých sa dá vojsť, verejný nie je.
- Dvere: príkaz, ktorý dvere sveta otvorí alebo zamkne, verejné meno nemá. Editor dvere ukladá, mód s nimi nič nerobí.
- Spanie a uloženie hry v kúpenom dome je herný skript; nevieme o ňom nič.
- Hotovo, keď: aspoň jeden priestor má posteľ, kuchynskú linku a stôl z overených modelov.

## 5. Autá

- Vytvorenie auta je verejne opísané a dvoma projektmi vyskúšané (`VI_CREATE_VEHICLE_ASYNC`, 14 buniek); posadenie hráča má meno príkazu. V našej hre neskúšané.
- Farba: nastavovací príkaz v tomto builde nie je, vzhľad sa skladá z „receptov“.
- Garáž a to, či auto prežije uloženie hry: verejne nič.
- Nové modely áut: mimo pravidiel (D-019).
- Kde ich predávať: appka Real Estate je na nehnuteľnosti. Auto potrebuje vlastnú dlaždicu v mriežke mobilu (F-0028) alebo inú appku hry.
- Hotovo, keď: kúpené auto stojí pri hráčovi, dá sa doň sadnúť a po reštarte hry ho mód vie privolať znova.

## 6. Vlastná dlaždica v mriežke mobilu

- Pätnásta dlaždica s vlastným názvom už v pokuse bola (F-0028). V móde nie je.
- Treba pre autá a ostatné obchody (krok 5) a pre „Moje veci“.
- Hotovo, keď: dlaždica módu otvorí zoznam v štýle hry.

## 7. Save slot

- Zistiť, ako mód spozná, ktorý save je načítaný, aby evidencia vlastníctva išla so savom sama. Dovtedy je slot meno v `shop.json`.

## 8. Licencia a zverejnenie

Rozhodnutie vedúceho (D-011). Do tej doby balík ani editor mimo tímu nejdú. Otvorené otázky:

- fakty a názvy z verejných projektov (D-018);
- knižnice, z ktorých je zostavený editor, a ich kontrola (D-019);
- či smie používateľ na svojom počítači čítať archívy hry cudzím nástrojom pre vlastnú potrebu (D-019).

## Hotové kroky

| Krok | Kedy | Kde je to zapísané |
|---|---|---|
| HelloVodka v hre | 13. 12. 2026 | F-0015 |
| Volanie príkazov hry z módu | 13. 12. 2026 | F-0025, F-0033 |
| Peniaze: čítanie a platba | 13. 12. 2026 | F-0034 |
| Predmety vo svete | 13. 12. 2026 | F-0033, F-0036 |
| Inzeráty v appke hry | 13. 12. 2026 | F-0031, F-0032, D-016 |
| Vlastný mobil módu | zrušený 13. 12. 2026 | D-016 |
| Priestory zo súborov editora v appke hry, kúpa, zariadenie po reštarte | 13. 12. 2026 | F-0038 |
| Kópia savov módom pri štarte hry | 13. 12. 2026 | D-021, F-0038 |
| Živý náhľad z editora v hre (strana módu) | 13. 12. 2026, jeden beh | F-0038, LIVE-PREVIEW.md |
| Otočenie predmetu | 13. 12. 2026, jeden beh | F-0039 |
| 3D pohľad v editore | 13. 12. 2026, okno len odfotené | EDITOR.md |

## Staré čísla krokov

Nálezy a rozhodnutia spred večera 13. 12. 2026 odkazujú na kroky predošlého plánu. Kde sú dnes:

| Starý krok | Čo to bolo | Kde je to teraz |
|---|---|---|
| 1 | pracovná kópia a zamknuté verzie | platí ďalej (P-02, pravidlá v `docs/DEVELOPMENT.md`) |
| 2 | HelloVodka v hre | hotové |
| 3, 4 | mobil módu nad hrou a jeho vzhľad | zrušené (D-016) |
| 5 | tick a volanie príkazov | hotové (F-0025, F-0033) |
| 6 | peniaze | hotové (F-0034) |
| 7 | predmety a autá | predmety hotové (F-0033); autá sú krok 5 |
| 8 | nehnuteľnosti a nové miesta | hotové pre vlastné priestory (D-016); dom je krok 4 |
| 9 | appka v hernom mobile | inzeráty v appke Real Estate hotové; vlastná dlaždica je krok 6 |
| 10 | save slot | krok 7 |
| 11 | licencia a zverejnenie | krok 8 |
