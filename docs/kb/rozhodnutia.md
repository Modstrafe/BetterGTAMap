# Rozhodnutia

Každé rozhodnutie má dôvod a to, čo by ho zmenilo. Rozhodnutie sa neprepisuje: keď prestane platiť, pridá sa nové a staré sa označí ako nahradené.

## D-001 C++20, bez cudzích knižníc

Mód aj SDK sú v C++20 a používajú len Windows API a štandardnú knižnicu. Runtime je pribalený v DLL.

Prečo: DLL sa načíta do cudzieho procesu a ľudia ju budú dostávať od iných ľudí. Jedna DLL bez závislostí sa ľahko kontroluje (zoznam importov sú štyri systémové knižnice) a nemá čo chýbať na cudzom PC. Pravidlo projektu navyše žiada bezpečnostnú kontrolu každého cudzieho kódu.

Zmenilo by to: potreba, ktorú sa neoplatí písať vlastnú (napríklad disassembler pre zložitejšie hooky). Vtedy knižnica so zdrojovým kódom, po kontrole.

## D-002 Všetko o hre je v textovom súbore, nie v DLL

> Pre realitnú appku a príkazy sveta od 13. 12. 2026 neplatí: pozri D-020.

Adresy, vzory bajtov, ukazovatele aj postupy („načítaj model, počkaj, vytvor auto“) sú v `builds\<build>.json`. DLL pozná len mená postupov.

Prečo: mapovanie hry bude dlho pokus a omyl. Nový nález má byť úprava textu a reštart hry, nie preklad. Nový build hry je nový súbor. A kto dostane balík, vidí, čo mód s hrou robí.

Zmenilo by to: postup, ktorý sa krokmi zapísať nedá. Vtedy pribudne nový druh kroku v `sdk/src/proc.cpp`.

## D-003 Funkcie hry sa volajú len z herného vlákna

Mód má vlastné vlákna na čakanie, kreslenie mobilu a vstup. Do hry siaha len z „ticku“: z miesta v kóde hry, kam si zavesí vlastnú funkciu.

Prečo: herné funkcie nie sú robené na volanie z cudzieho vlákna; výsledkom sú náhodné pády, ktoré sa nedajú ladiť.

## D-004 Poradie nákupu: peniaze prečítať, tovar odovzdať, peniaze odpočítať, zapísať

Keď zlyhá odovzdanie, peniaze ostanú. Keď zlyhá odpočítanie, hráč má vec zadarmo a mód to povie. Nikdy sa nestane, že hráč zaplatí a nedostane nič.

## D-005 Vlastníctvo si mód píše do vlastného súboru

`mods\VodkaShop\saves\<slot>.json`. Herný save mód nemení.

Prečo: tak to žiada plán („herný save mení len vtedy, keď to inak nejde“) a formát savov nepoznáme. Peniaze po nákupe si hra uloží sama.

Dôsledok: mód zatiaľ nevie, ktorý save je načítaný. Slot je meno v `shop.json`. Kto hrá viac savov naraz, musí ho prepínať ručne, kým nebude hotový krok 10 v [dalsie-kroky.md](dalsie-kroky.md).

## D-006 Záloha savov pred prvým zásahom

Skôr než si mód zavesí tick, skopíruje priečinky so savmi do `mods\VodkaShop\backups\<čas>\`. Drží posledných päť kópií. Originály len číta.

Prečo: pravidlo projektu. Mód síce savy nemení, ale mení stav hry, ktorý si hra potom uloží.

## D-007 Mobil je vlastné okno módu, kreslené cez GDI+

> Pre hru nahradené D-016: vlastný mobil ukazuje už len testovací program.

Mobil je priehľadné okno nad oknom hry, ktoré neberie myš ani klávesnicu. Kreslí sa cez GDI+, ktoré je súčasťou Windows. Otvára sa klávesom (F4) alebo kombináciou na ovládači.

Prečo: nezávisí od toho, ako hra kreslí, takže funguje hneď a dá sa celé testovať bez hry. Kresliť do obrazu hry by znamenalo zavesiť sa na Direct3D 12 vrstvy, čo je krehké a pri každej aktualizácii VODKA sa môže rozbiť.

Cena: nie je to herný mobil. Hra o ňom nevie a nezastaví sa pri ňom čas. V pravom celoobrazovkovom režime ho Windows nemusí zobraziť; v režime okna bez okrajov, v ktorom VODKA hru púšťa, ho vidno (overené v hre 13. 12. 2026). Že ho neotvára herný mobil a že hra dostáva tie isté klávesy, od D-013 neplatí.

Zmenilo by to: zmapovaný herný mobil. Vtedy sa obrazovky (`PhoneView`) budú posielať jemu namiesto vlastnému oknu; logika obchodu ostane.

## D-008 Obchody a vzhľad sú dáta

Obchod je záznam v `catalog.json`, vzhľad je `theme.json`, obrázky sú súbory. Nový obchod (zlatníctvo, realitka, čokoľvek) nepotrebuje novú DLL, iba postup v build súbore, ktorý vie tovar odovzdať.

Prečo: požiadavka, aby sa dali pridávať ďalšie obchody, a aby sa vzhľad dal doladiť podľa hry bez programátora.

## D-009 Testy bez hry

Falošná hra (`tests/fake_title`) je DLL s tým istým menom modulu a s funkciami, ktoré sa správajú tak, ako predpokladáme, že sa správa hra. Falošný launcher (`tests/host`) načíta módy rovnako ako vrstva.

Prečo: hra sa spúšťa dlho a chyba v móde ju zhodí. Všetko, čo sa hry netýka, sa má pokaziť v teste, nie v hre.

Hranica: testy nevedia nič o skutočnej hre. Zelené testy neznamenajú, že nákup v hre funguje.

## D-010 Obrázky len vlastné

V mobile ani v balíku nie je nič vystrihnuté z hry: žiadne ikony, logá, snímky vozidiel. Bez obrázka mobil kreslí symbol zo systémového písma.

Prečo: pravidlo projektu o šírení častí hry. Vzhľad sa hernému mobilu môže priblížiť farbami, rozmermi a písmom, nie kópiou jeho grafiky.

## D-011 Licencia a zverejnenie – nerozhodnuté

V repozitári nie je `LICENSE`. Rozhoduje vedúci projektu (podľa plánu je to právna otázka na eskaláciu). Čo pri tom zvážiť: mód je vlastný kód bez cudzích častí; načíta sa do programu pod GPL-3.0-or-later (larp, a teda aj VODKA), takže bezpečná voľba je licencia zlučiteľná s GPL-3 (MIT, alebo priamo GPL-3.0-or-later); balík nesmie obsahovať nič z hry.

## D-012 Mapovanie vlastnou sondou, nie cudzím programom

> Hranicu „sonda nezapisuje“ zmenilo D-014.

Na hľadanie hodnôt a adries v bežiacej hre slúži `VodkaProbe.dll` (postup P-11): vlastný kód, ktorý v procese hry iba číta pamäť.

Prečo: pravidlo projektu nedovoľuje spustiť cudzí nástroj bez bezpečnostnej kontroly, a prehľadávač pamäte je presne taký nástroj. Sonda vie to, čo na mapovanie treba (hľadanie hodnoty, zúženie, cesty ukazovateľov, vzory, odkazy v kóde), a jej výstup je rovno v tvare pre build súbor.

Hranica: sonda nezapisuje. Zápis do hry (odpočítanie peňazí) robí len VodkaShop, ktorý si predtým zálohuje savy.

## D-013 Do obchodov sa vchádza z herného mobilu; ikona v jeho mriežke zatiaľ nie

> Nahradené D-016: riadok „OBCHODY [G]“ ani kláves F4 v hre už nie sú.

Keď má hráč herný mobil na domovskej obrazovke, mód pridá nad herné riadky s klávesmi vpravo dole vlastný riadok „OBCHODY“ s klávesom G, nakreslený tak ako herné (F-0021). G herný mobil odloží a vytiahne mobil módu s obchodmi. „Späť“ na domovskej obrazovke módu herný mobil vráti; Esc zavrie obchody bez neho. F4 ostáva ako priama cesta odkiaľkoľvek.

Kým je mobil módu hore, klávesy hry dostáva len on (F-0020). Obraz hry za ním je stlmený, aby bolo jasné, že hra čaká.

Prečo takto: požiadavka je, aby obchody boli v hernom mobile a pasovali do hry. Na obrazovku herného mobilu sa kresliť nedá (S-010) a pridať dlaždicu do jeho mriežky znamená zapisovať do rozhrania hry, ktorého stavbu nepoznáme (F-0019). Riadok s klávesom je miesto, kde hra sama hovorí, čo sa na tejto obrazovke dá spraviť, a mód tam vie byť na nerozoznanie.

Cena: medzi ikonami herného mobilu obchody nie sú; hráč ich nájde len v riadkoch s klávesmi. Hák klávesnice je vec, ktorú treba pri bezpečnostnej kontrole vysvetliť (F-0020). Stav herného mobilu mód číta z pamäte hry podľa build súboru; pri novom builde hry treba časť `game_phone` nájsť znova, dovtedy funguje len F4.

Zmenilo by to: rozhodnutie vedúceho ísť cestou skutočnej ikony (krok 9 v [dalsie-kroky.md](dalsie-kroky.md)).

Nastavenie: `shop.json`, časť `game_phone` (kláves, vypnutie), a `theme.json`, časti `prompts` a `dim`.

## D-014 Sonda smie v laboratórnom režime zapisovať do pamäte hry

> Hranicu „do herného stavu sa nezapisuje“ zmenilo D-017.

Mení hranicu z D-012. `VodkaProbe.dll` má príkazy na zápis (`w`, `wb`, `cp`, `alloc`). Fungujú len v bežiacej hre a len vtedy, keď vedľa `probe.json` leží súbor `lab.on`; ten vytvára `tools\install.ps1 -Probe -Lab` a každá inštalácia bez `-Lab` ho zmaže. Sonda zapnutý zápis zapíše do logu ako varovanie.

Prečo: ikona v mriežke herného mobilu (D-015) sa bez skúšania zápisov nájsť nedá. Čítaním sa dá zistiť, ako veci v pamäti ležia; či hra zápis prijme, ukáže len zápis.

Pravidlá pri laboratórnom behu: savy sú pred štartom skopírované (`tools\game.ps1 start` to robí vždy); každý zápis sa zapíše s pôvodnou hodnotou a na konci sa vráti; do balíka pre hráčov sonda nejde vôbec, takže tento režim sa k hráčovi nedostane. Hra si počas behu sama ukladá, preto sa nezapisuje do herného stavu (peniaze, veci, poloha), len do rozhrania mobilu.

## D-015 Cieľ je skutočná appka v hernom mobile, text v angličtine

Rozhodol zadávateľ 13. 12. 2026 po vyskúšaní riadku „OBCHODY [G]“ (D-013): obchody majú byť v mriežke herného mobilu ako appka s ikonou, majú sa kresliť v hernom mobile a nie v druhom mobile módu, majú vyzerať ako súčasť hry, texty v hre a dokumentácia pre komunitu majú byť po anglicky. Chce aj nové objekty v hernom svete, nielen to, čo hra sama predáva.

Čo to mení: D-013 je medzistav na skúšanie, nie výsledok. Krok 9 v [dalsie-kroky.md](dalsie-kroky.md) je hlavná práca. Mód na to musí zapisovať do rozhrania bežiacej hry; rozsah a poistky tohto zápisu treba opísať v `CITAJ-MA.txt` a pri bezpečnostnej kontrole.

Znalostná báza ostáva po slovensky (pracovný jazyk tímu), s anglickým úvodom v `README.en.md`.

## D-016 Nové priestory sa predávajú v realitnej appke hry

Rozhodol zadávateľ 13. 12. 2026 večer: nové priestory majú byť v realitách hry, dajú sa tam kúpiť a dajú sa pozrieť. Mód preto svoje nehnuteľnosti z `catalog.json` vkladá ako inzeráty do appky Real Estate (F-0032), používa jej vlastný hárok „Buy / Set Destination / View on Map“ a po kúpe postaví na mieste objekty (F-0033). „Set Destination“ aj „View on Map“ hráča na miesto presunú: príkaz na značku v mape nepoznáme.

Vlastné okno módu, riadok „SHOPS [G]“ a kláves F4 (D-007, D-013) v hre nie sú vôbec a nedajú sa zapnúť ani nastavením. Zadávateľ to 13. 12. 2026 o 19:16 povedal výslovne: žiadny vlastný doprogramovaný mobil, všetko má byť v mobile, ktorý v hre už je. Kód mobilu ostal v SDK len pre testovací program: okno vznikne iba vtedy, keď hostiteľský program vyváža `vmod_test_host` (`tests/host/host.cpp`), čo hra nerobí. Nastavenia `keys`, `pad` a `game_phone` zo `shop.json` zmizli.

Dôsledok: obchody, ktoré v hre ešte miesto nemajú (autá, klenoty), hráč v hre nevidí. Príklady v `catalog.json` ostávajú pre testovací program.

Otvorené: vlastná dlaždica „Marketplace“ v mriežke (F-0028) v móde ešte nie je. Inzerátov módu sa zmestí 16: pole hry mód vymení za väčšie (F-0036).

## D-017 Mód mení herný stav: peniaze a objekty vo svete

Mení hranicu z D-014 („do herného stavu sa nezapisuje“). Kúpa berie hotovosť funkciou hry „vziať predmet“ (F-0034) a priestory sú objekty vyrobené príkazom hry (F-0033). Do pamäte hry sa pri tom nič nezapisuje priamo: obe zmeny robí hra vlastným kódom.

Pravidlá: platí sa len z vrecka a len keď je v ňom viac než cena; keď sa stav peňazí nedá prečítať, kúpa sa odmietne (iba pri `"buy_without_money": true` sa zapíše bez platby a v zázname to stojí); vlastníctvo je v súbore módu (D-005), nie v save; objekty mód pri každom štarte postaví znova a v save po nich nič neostáva. Záloha savov pred behom platí ďalej (D-006).

V behu 11 sa to skúšalo v hre so skutočným savom: 100 $ odobratých a vrátených, hráč presunutý v okolí bytu. Záloha savov z 18:32 existuje. V behoch 11 a 12 mód kúpil oba priestory (4 500 $ a 8 500 $); peniaze sa v behu 12 vrátili a záznam o vlastníctve sa z inštalácie odstránil, takže sav má peniaze ako pred skúškami a oba priestory sú na predaj (F-0034, F-0036). Zálohy savov z 18:32, 19:31 a 19:50 existujú.

## D-018 Fakty z verejných projektov – otázka na vedúceho

Adresy a tvar niektorých funkcií, mená príkazov a názvy modelov objektov pochádzajú z verejných projektov: ViceHook, Kerosene a KillianG/gta6-mod-sdk (kód pod MIT), z databázy mien príkazov projektu ScriptHook VI (CC BY 4.0, zobrazuje ju aj stránka ViceHook) a z ďalších zdrojov uvedených v F-0025 a F-0026 (OpenRAGE, VISE). Prevzali sa fakty, žiaden kód; každý fakt je overený proti vlastnej kópii hry a v nálezoch je uvedený zdroj. Názvy modelov sú mená súborov z archívov hry, ako ich zverejnil ViceHook; v repozitári je len tých pár, ktoré mód používa.

Stav: **nerozhodnuté, patrí k D-011.** Vedúci má povedať: (1) či takéto použitie stačí uviesť v poďakovaní (`NOTICE`), (2) či názvy modelov v `catalog.json` a v knižnici editora (`editor/data/props.json`, 18 názvov) nie sú „časť hry“ v zmysle pravidla o šírení, (3) licenciu repozitára. Dovtedy sa balík nezverejňuje.

## D-019 Priestory sa kreslia v editore mimo hry; jeden priestor je jeden súbor

> Časť „bez mapy“ nahradilo D-022 (13. 12. 2026): hra slúži ako živý náhľad a editor dostáva vlastný 3D pohľad a čítač archívov. Ostatné platí.

Požiadavka zadávateľa z 13. 12. 2026: priestory sa nemajú skladať skúšaním v hre, ale v rýchlom editore, ktorý beží aj na slabšom počítači, s prehľadným ovládaním; má vedieť, čo je priestor zač, či je na predaj, ktoré dvere sa dajú otvoriť, pridávať predmety z hry (dom má mať aspoň posteľ a základ kuchyne) a pripraviť aj vlastné autá do obchodu.

Rozhodnuté:

- Editor je samostatný program `VodkaEdit` v priečinku `editor\`, napísaný v Ruste. Hru nepotrebuje a nič z hry nečíta. Návod: [docs/EDITOR.md](../EDITOR.md).
- Jeden priestor je jeden súbor `mods\VodkaShop\premises\<id>.json` (`"format": 1`). Mód ich číta pri štarte po `catalog.json`; chybný súbor preskočí a napíše do logu prečo. Formát je v [formaty.md](formaty.md) a v `docs/MODDING.md`.
- Polohu z hry editor dostáva zo súboru `live.json`, ktorý mód zapisuje najviac dvakrát za sekundu (`"live_position"` v `shop.json`). Je to jediné spojenie medzi hrou a editorom a ide len jedným smerom.
- Knižnica predmetov v editore obsahuje len modely, ktoré niekto videl v hre fungovať (teraz 18, F-0033). Vlastné názvy si používateľ pridá do svojej knižnice v `%APPDATA%\VodkaEdit\`; tá do repozitára nejde.
- Dvere, poznámky a autá editor ukladá, mód ich zatiaľ nepoužíva: príkaz na dvere sveta verejne známy nie je a autá mód ešte nevie odovzdať.

Čo sa zámerne nerobí:

- **Mapa hry v editore.** Každá známa cesta k mape (textúra mapy, rozmiestnenie budov, výšky terénu) znamená rozšifrovať archívy hry cudzím nástrojom s kľúčmi z herného programu. To naráža na dve pravidlá plánu: cudzí nástroj bez kontroly QA a práca s hernými súbormi. Výstup by navyše bol časť hry a nesmel by do repozitára ani k iným ľuďom. Rešerš: [docs/research/editor-map-vehicles-doors.md](../research/editor-map-vehicles-doors.md). Náhrada bez archívov: poloha z bežiacej hry (`live.json`), neskôr bod z mapy hry cez príkaz na cieľ cesty a výška zeme cez príkaz hry; ako podklad vlastná snímka mapy, ktorá ostane na počítači používateľa.
- **Nové modely áut.** Potrebovali by prebalené archívy a vypnutie kontroly podpisu archívov v pamäti hry. To je zásah mimo módu a mimo pravidiel. Reálne sú len autá, ktoré v hre už sú.

Otázky pre vedúceho (patria k D-011): (1) knižnice Rustu, z ktorých je editor zostavený (eframe/egui, serde, rfd, image, dirs a ich závislosti), sú cudzí kód stiahnutý z crates.io; pred zdieľaním editora ich má QA prejsť tak ako každý cudzí nástroj, (2) či smie používateľ na svojom počítači použiť nástroj na čítanie archívov pre vlastnú potrebu, ak z toho nič nejde von.

Stav: editor aj čítanie súborov v móde sú skúšané len bez hry.

## D-020 Adresy pre realitnú appku a svet sú v kóde, s kontrolou pred použitím

Mení D-002. Adresy príkazov sveta, funkcií na peniaze a všetkého, čo mód potrebuje v appke Real Estate, sú napísané v `sdk/src/world.cpp` a `mods/shop/src/gamebridge.cpp`, nie v `builds\<build>.json`. Vznikli pri pokusoch 13. 12. 2026, kde každá potrebuje aj kontrolu bajtov, identifikátor príkazu a poradie háčikov, a to build súbor opísať nevie.

Poistky: mód tieto časti zapne len pre build `b99f876b74d4a77f`; každú adresu pred použitím overí bajtmi (príkazy aj identifikátorom); keď jedna z trinástich kontrol mostu nesedí, nezapne sa nič z neho.

Cena: nový build hry znamená nový preklad DLL, nie úpravu textového súboru. Build súbor a jeho postupy (`procs`) ostávajú pre testovací program a pre obchody, ktoré v hre ešte nie sú.

Čo by to zmenilo: keď sa adresy ustália, presunúť ich do build súboru aj s kontrolami.

## D-021 Mód kopíruje savy pri každom štarte hry

Spresňuje D-006 a D-017. Do večera 13. 12. 2026 sa kópia savov robila len na starej ceste nákupu (tick a postupy z build súboru). Nákup v appke Real Estate tú cestu nepoužíva, takže inštalácia pre hráča brala peniaze bez kópie; pri skúškach to zakrylo, že savy kopíruje aj `tools\game.ps1 start`. Od opravy mód pre build, v ktorom predáva, skopíruje priečinky so savmi hneď pri štarte hry, skôr než spustí časť, ktorá berie peniaze a stavia predmety. Raz za hru, nie pri každej výmene módu za behu. Stráži to test v `tools\test.ps1`.

Stav: skúšané len testami bez hry. V hre treba vidieť riadok `save backup: 1 save folder(s) copied` (krok 1 v [dalsie-kroky.md](dalsie-kroky.md)).

## D-022 Mapa v editore: najprv hra ako náhľad, popri tom vlastný čítač archívov

Mení časť D-019 („bez mapy“). Editor s 2D plánom na prázdnej mriežke je bez mapy nepoužiteľný: treba celý svet v 3D, voľný pohyb v ňom a skladanie priestorov z herných objektov. Rozhodnuté 13. 12. 2026 človekom, ktorý prácu zadáva, z dvoch ciest naraz:

1. **Hra ako náhľad (hneď).** Editor píše rozpracovaný priestor do `preview.json` v priečinku módu, mód ho hneď postaví v bežiacej hre a odpovie v `preview-state.json`. 3D náhľad je teda skutočný svet hry. Formát je v [../LIVE-PREVIEW.md](../LIVE-PREVIEW.md).
2. **Vlastný čítač archívov a 3D pohľad v editore (práca na týždne).** Editor číta archívy hry z disku majiteľa a kreslí z nich mapu.

Podmienky pre bod 2, platia bez výnimky:

- Číta sa len vlastná kópia hry, len na čítanie. Do priečinka hry sa nič nezapisuje.
- Kľúče sa berú až za behu z herného programu na PC majiteľa. Nie sú v kóde, v repozitári, v balíku, v logu ani v poznámkach.
- Nič, čo z archívov vznikne (zoznamy, modely, textúry, terén, medzipamäť), nejde do repozitára, do balíka ani k iným ľuďom. Medzipamäť je mimo repozitára na PC majiteľa.
- Čítač je vlastný kód písaný podľa verejných popisov formátu. Cudzí nástroj sa nespúšťa a cudzí kód sa nepreberá, kým to neprejde kontrolou a rozhodnutím vedúceho (D-018).
- Mimo dosahu ostáva: nové modely áut a objektov vložené do hry, prestavané archívy, vypnutie kontroly archívov v hre.

Čo z toho vyplýva pre „import modelov a častí mapy“: používateľ módu vie do priestoru vložiť ľubovoľný model, ktorý v hre už je (podľa mena), a posunúť ďalej súbor priestoru. Každý ďalší používateľ číta mapu z vlastnej kópie hry. Vlastné nové modely do hry týmto nevzniknú.

Otázka na vedúceho ostáva otvorená (plán mu právne otázky vyhradzuje): či čítanie a dešifrovanie archívov vlastnej kópie v editore, ktorý sa má šíriť komunite, je v poriadku. Do odpovede sa editor ani balík nedáva mimo tím (ako v D-011 a D-019).

Stav 13. 12. 2026 večer: živý náhľad je v móde aj v editore a strana módu prešla v hre (F-0038); editor má 3D pohľad. Čítač: hlavičky všetkých 12 archívov prečítané (magic `9FPR`, čísla sedia s veľkosťou súborov). Krok s kľúčom z herného programu automatická kontrola relácie dvakrát zamietla; nespustil sa a neobchádza sa. Kód na tabuľku obsahu existuje, skúšaný len na vymyslených dátach.

Stav 14. 12. 2026 ráno: pribudla tretia cesta, ktorá archívy nepotrebuje. Mód v bežiacej hre zmeral tvar celej mapy (výšky zeme a striech po 2 m, 9 762 dlaždíc, 12,5 × 17,7 km; F-0041, F-0042) a editor ju celú ukazuje v 3D: terén, budovy ako kvádre, more. Sú to len výšky, bez textúr, skutočných modelov a interiérov. Dlaždice ostávajú na PC autora (`%LOCALAPPDATA%\VodkaEdit\map`), do repozitára ani do balíka nejdú. Autor má mapu v editore, hráč ju nepotrebuje: súbory miest mu mód postaví do existujúcej mapy hry. Živý náhľad prešiel aj z okna editora (F-0042). Čítač archívov stojí tam, kde stál; skutočný vzhľad mapy (textúry, modely) bez neho nebude.
