# Slepé uličky

Čo sa skúšalo a nevyšlo. Pred novým pokusom sa pozri sem.

## S-001 Hľadanie funkcií podľa textov v súbore hry

Skúšalo sa: nájsť v module hry mená skriptových príkazov alebo texty typu „cash“, „money“, „create vehicle“ a od nich sa dostať k funkciám.

Výsledok: nič použiteľné. Mená v tomto builde nie sú (nález F-0007).

Čo namiesto toho: hľadať za behu vlastnou sondou. Peniaze cez hľadanie hodnoty v pamäti, funkcie cez miesta, kde ich hra sama volá ([postupy.md](postupy.md), P-04, P-05 a P-11).

## S-002 Čítanie herných hodnôt zo súboru

Skúšalo sa: prečítať zo súboru hry hodnoty na adresách z nálezu F-0005 (ukazovateľ na hráča, príznaky pauzy).

Výsledok: tá časť `.data` v súbore nie je, vzniká až v pamäti (F-0004). Zo súboru sa dajú overiť len bajty kódu.

## S-003 Hotový zoznam funkcií alebo SDK pre túto hru na webe

Skúšalo sa: nájsť verejnú dokumentáciu k ViceHook (`vicehook.dll`, spomína ho README VODKA) alebo zoznam skriptových príkazov tejto hry.

Výsledok: 12. 12. 2026 sa nenašlo nič, na čom by sa dalo stavať.

**Už neplatí (13. 12. 2026).** Dôkladnejšia rešerš našla ViceHook, ScriptHook VI a dve verejné databázy príkazov pre presne tento build; ich údaje sedia so súborom hry (F-0025). Slepá ulička bola v hľadaní, nie vo veci: prvé hľadanie bolo krátke a podľa zlých slov.

Ostáva v platnosti: sú to cudzie DLL a cudzí kód. Spustiť ich alebo z nich kopírovať smie tím až po bezpečnostnej kontrole a rozhodnutí vedúceho. Fakty z nich (adresy, tvary štruktúr) si mód overuje sám na súbore a v hre.

## S-004 Vstup cez spoločnú stránku vrstvy (`LARP_TRAINER`)

Skúšalo sa: použiť mechanizmus, ktorým larp posiela módu tlačidlá ovládača a počas otvoreného menu ich hre zadrží.

Výsledok: vo VODKA nie je (F-0010). Mód si vstup číta sám. Klávesy hre zadržiava vlastným hákom klávesnice (F-0020); tlačidlá ovládača zadržať nevie.

## S-005 CMake generátor „Visual Studio 18 2026“

Skúšalo sa: `cmake -G "Visual Studio 18 2026"`.

Výsledok: na tomto PC zlyhá s MSB8036 (nenájde Windows SDK 10.0.26100.0), hoci ten istý kompilátor cez Ninja prekladá bez problémov. `tools\build.ps1` preto používa Ninja a prostredie si berie z `vcvars64.bat`.

## S-006 Textové menu

Prvá verzia mala obyčajné textové menu v rohu obrazovky. Fungovalo, ale nezodpovedá požiadavke, aby obchody vyzerali ako appka alebo webstránka v mobile. Nahradil ho mobil (D-007). Kód textového menu je preč; nevracať sa k nemu.

## S-007 Okno módu viditeľné už pri štarte hry

Skúšalo sa: pásik s pokynmi sondy ukázať hneď, ako existuje okno hry.

Výsledok: vrstva si pri prvom obraze vybrala pásik ako okno hry a hra ostala biela (F-0018). Nepomáha, že okno neberie fokus ani že je malé; rozhoduje len to, že je viditeľné a navrchu.

Čo namiesto toho: každé okno módu čaká na `vmod::game_window_settled`. Vlastné okno mimo SDK si túto podmienku musí pýtať samo.

## S-008 Cesta k objektu mobilu z vlastných dát hry

Skúšalo sa: nájsť reťaz ukazovateľov, ktorá vedie od pevného miesta v module hry k objektu domovskej obrazovky mobilu (`chain` v sonde), aby ho mód nemusel hľadať.

Výsledok: v behu 1 viedla cesta `[[t+0xa0d2288]+0x240]`; v behu 2 bolo na `t+0xa0d2288` pri otvorenom mobile 0 a výpisy `chain` z oboch behov nemali spoločnú ani jednu cestu. Tabuľky, cez ktoré cesty idú, sú usporiadané podľa hashov a v každom behu vyjdú inak.

Čo namiesto toho: objekt sa hľadá na halde hry podľa tabuľky jeho triedy, raz za beh (F-0019).

## S-009 Rozpoznať stav mobilu podľa hodnoty v ňom alebo podľa polohy

Skúšali sa dve pravidlá, ako medzi dvoma tuctami rovnakých objektov „stav výberu“ spoznať ten, ktorý patrí mobilu. Obe vyzerali overene a obe zlyhali až v ďalšom behu.

1. Hodnota `0xF45B030D` na `+0x198`. V zázname ju mal objekt mobilu a pri porovnaní „mobil hore, mobil preč“ vyzerala ako jeho značka. Majú ju však všetky objekty triedy. Mód si v behu 3 vybral cudzí objekt a riadok „OBCHODY“ sa neukázal.
2. Poloha: objekt stavu leží 0x1E0 bajtov za objektom obrazovky. Platilo to v behoch 1 až 4. V behu 5 medzi nimi ležalo 0x42F0 bajtov a za obrazovkou bol objekt inej triedy.

Poučenie: „je to tak vo všetkých behoch, čo som videl“ nie je dôvod, prečo by to tak malo byť. Pravidlo sa má opierať o väzbu, ktorú si drží sama hra (ukazovateľ), nie o to, čo vyšlo rovnako. Značku treba porovnať s ostatnými objektmi tej istej triedy, nie len s tým istým objektom v inom stave.

Čo namiesto toho: ukazovatele obrazovka → záznam → miesto → stav a dva spätné (F-0019).

## S-010 Nakresliť ikonu obchodov na obrazovku herného mobilu

Skúšalo sa (úvahou a meraním, nie kódom): položiť vlastné okno s ikonou presne na voľné miesto v poslednom rade appiek herného mobilu.

Výsledok: nejde to tak, aby to sedelo. Herný mobil je trojrozmerný predmet v ruke postavy: je naklonený, kýve sa a osvetľuje ho scéna (F-0019). Ploché okno nad hrou sa s ním nehýbe, nemá jeho sklon ani svetlo, a polohu mobilu na obrazovke mód nepozná.

Čo namiesto toho: mód sa hlási tam, kde je rozhranie hry ploché a stojí, v riadkoch s klávesmi vpravo dole (F-0021). Skutočná ikona v mriežke znamená zápis do rozhrania hry (F-0019, krok 9 v [dalsie-kroky.md](dalsie-kroky.md)).

## S-011 Prepis textu menovky na halde a „vrátenie“ bajtov po čase

Skúšalo sa (beh 8): nájsť na halde hry text menovky zvolenej appky (`findstrw Scooter Bros`), prepísať ho rovnako dlhým textom a pozrieť, či sa zmení menovka na mobile. Menovka sa nezmenila ani po odchode výberu a návrate. Po asi 40 sekundách sa pôvodné bajty zapísali späť.

Výsledok: hra o pár sekúnd spadla (`crashes.log`, 13. 12. o 01:20:40, čítanie z adresy `0xffffffffffffffff`, v registri `rdx` bajty textu „Bros“). Nájdený text bol mŕtva kópia v uvoľnenom bloku. Kým sa „vracal“, hra si blok vzala na niečo iné a zápis jej prepísal živý objekt textom.

Čo si z toho odniesť:

- Text nájdený hľadaním obsahu nemusí byť ten, z ktorého hra kreslí. Menovka sa berie odinakiaľ.
- Pred zápisom na haldu overiť, že adresa leží v živom objekte, ku ktorému vedie ukazovateľ zo známej štruktúry (hlavička bloku podľa F-0019 nestačí, aj uvoľnený blok ju môže mať).
- „Vrátiť pôvodné bajty“ sa smie len vtedy, keď tam stále sú tie, ktoré sme zapísali. Inak nezapisovať nič.
- Po každom zápise skontrolovať, že hra beží, a na konci behu pozrieť `crashes.log`.

## S-012 Tabuľka úloh podľa verejných poznámok

Beh 11. Po `VI_CREATE_OBJECT_ASYNC` sa mal výsledok hľadať cez tabuľku rukovätí úloh (posuny z verejných poznámok k tomuto buildu). Hľadanie úlohu nenašlo, hoci bola hotová. Funguje čítať úlohu na adrese, kde bola pripnutá (pripnutá úloha sa nesťahuje), a overiť ju triedou (F-0033). Posuny tabuľky sú zo `sdk/src/world.cpp` preč.

## S-013 Vlastný kľúč obrázka bez záznamu hry

Beh 11. Položka rozhrania s kľúčom obrázka, ktorý hra nepozná, ostala prázdna a náš háčik na `resolve` sa vôbec nezavolal: rozhranie sa najprv pýta `find` a pri nule končí. Riešenie je nahradiť aj `find` a odpovedať záznamom obrázka, ktorý je načítaný (F-0030).

## S-014 Vlastný text cez príkaz `text`

Beh 11. Príkaz `text` s naším vlastným hashom vráti prázdny text, hoci hľadanie textu podľa hashu (`t+0x37580D0`) je nahradené a pre menovky funguje: formátovacia cesta príkazu sa pýta inde. Vlastné texty preto idú len tam, kde rozhranie berie hash (názov, miesto), a texty s číslom len s hashmi hry. Riadok „Owned“ pri kúpenom inzeráte zatiaľ nie je.

## S-015 Zmena čísla v hlavičke „N Properties Available“

Beh 11. Prepis zabaleného čísla v parametroch tohto textu v háčiku na príkaz `text` hlavičku nezmenil: ostala „7“. Skúšané raz; možné príčiny sú iné miesto hodnoty v objekte čísla alebo text vyrobený skôr, než háčik beží.

## S-016 Zmazať objekt z iného skriptu, než ktorý ho vyrobil

Beh 11. `DELETE_ENTITY` zavolaný v inom skripte, než v ktorom objekt vznikol, objekt nezmaže; `vmod::world::remove` preto čaká na „svoj“ skript a po čase to vzdá. Z dvadsiatich skúšobných objektov ich tak niekoľko ostalo stáť do konca behu. Objekty treba vyrábať aj mazať z jedného, stále bežiaceho skriptu, alebo rátať s tým, že zmiznú až s reštartom hry. V save neostávajú: behy 12 a 13 začali bez predmetov z predošlého behu (F-0036).

## S-017 Chôdza klávesmi naslepo

Beh 11. Vyviesť postavu z bytu podržaním W sa nepodarilo: smer sa počíta od kamery a tú hra po chvíli nečinnosti prepne na filmovú. Miesto vonku sa našlo presunom hráča príkazom na skúšobné súradnice a čítaním, kde dosadol (F-0033).

## S-018 Dva moduly s háčikom na tej istej funkcii

Beh 11. Pokusný modul WorldLab aj VodkaShop háčkujú začiatok obsluhy `PLAYER_PED_ID`. Druhý načítaný modul tam nenájde očakávané bajty (je tam skok prvého) a svoju časť nezapne: „PLAYER_PED_ID: NOT bound … no props, no teleport“. Nič sa nepokazí, ale mód potom nestavia predmety a nepresúva hráča. Pred načítaním jedného treba druhý vybrať (`tools\probe.ps1 unload`).

## S-019 Predmety položené na výšku postavy

Behy 11 a 12. Predpoklad, že predmet položený na výšku postavy sám dosadne na zem, neplatí: predmety nepadajú a pohovka, stolík, lampa a slnečník viseli meter vo vzduchu. Výšku treba zadať: poloha postavy mínus asi 1,0 m, na svahu po kuse (F-0033). Kým mód nevie výšku zeme prečítať z hry, dolaďuje sa pohľadom v hre.

## S-020 Skúšky v hre, keď na počítači niekto pracuje

Behy 11 až 13. Skript, ktorý hre posiela klávesy a fotí obrazovku, si okno hry ťahá dopredu. Človek pri počítači potom píše do hry (otvoril sa mobil, potom menu „MFG Unlocker“) a klávesy skriptu prepli položku v tom menu (F-0037). Snímky zachytili cudzie okná a museli sa zmazať. Kontrola fokusu pred každým klávesom zabráni len tomu druhému. Skúšky s klávesmi patria na voľný počítač; inak len to, čo fokus nepotrebuje (P-13).

## S-021 Sken mapy z veľkej výšky a „kolízia načítaná“ ako znamenie

Beh 17 (F-0040). Hráč zamrznutý vysoko nad mapou, aby bol z jednej zastávky vidieť veľký kus: od asi 310 m nad zemou sa zem pod ním nenačíta vôbec a už 180 m nad zemou sa načítaný kus o 2–4 s zmenší zo štvorca 400 m na asi 80 × 80 m. Na zemi a do 130 m nad ňou ostáva kruh asi 150 m. `HAS_COLLISION_LOADED_AROUND_ENTITY` hlási áno 0,1 s po každom presune, aj keď zem neodpovedá; čakať treba na odpoveď `GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD` pod hráčom. Visieť nad prázdnym morom mimo mapy nemožno: hra hráča zabije a oživí inde.
