# Báza znalostí

Čo o hre a o VODKA vieme, odkiaľ to vieme a čo z toho je overené. Píše sa sem priebežne; nález, ktorý tu nie je, neexistuje.

| Súbor | Čo v ňom je |
|---|---|
| [nalezy.md](nalezy.md) | Nálezy F-0001 … – jedno zistenie, jeho zdroj a stav |
| [mapa-funkcii.md](mapa-funkcii.md) | Funkcie a hodnoty hry, ktoré mód potrebuje, a či sú nájdené |
| [formaty.md](formaty.md) | Formáty súborov: súbory módu a to, čo vieme o súboroch hry |
| [rozhodnutia.md](rozhodnutia.md) | Rozhodnutia D-001 … a prečo padli |
| [slepe-ulicky.md](slepe-ulicky.md) | Čo sa skúšalo a nevyšlo, aby to nikto neskúšal znova |
| [postupy.md](postupy.md) | Návody krok za krokom |
| [dalsie-kroky.md](dalsie-kroky.md) | Čo treba spraviť ďalej, v poradí |

## Stavy

- **OVERENÉ** – zistenie sa potvrdilo dvakrát, z toho raz po reštarte hry. Pri zisteniach, ktoré sa netýkajú bežiacej hry (zdrojový kód, súbor na disku), stačí, že ich vie ktokoľvek zopakovať podľa uvedeného zdroja; pri stave je to napísané.
- **PREDPOKLAD** – všetko ostatné. Na predpoklade sa dá stavať pokus, nie vydanie.

Hra sa pri vývoji spúšťa aj bez človeka pri klávesnici (`tools\game.ps1`, postup P-13); každé také spustenie je nový beh hry a počíta sa ako potvrdenie „po reštarte“. Ktoré nálezy o bežiacej hre sú OVERENÉ, je napísané pri každom z nich.

## Ako pridať nález

1. Pridaj na koniec [nalezy.md](nalezy.md) ďalšie číslo: čo si zistil, ako (nástroj, postup, aby sa to dalo zopakovať), na ktorom builde hry, a stav.
2. Ak ide o funkciu alebo hodnotu, ktorú mód používa, zapíš ju tam, kde ju mód číta, aj s bajtmi na kontrolu (dnes `sdk/src/world.cpp` alebo `mods/shop/src/gamebridge.cpp`, D-020; build súbor používa už len testovací program), a uprav riadok v [mapa-funkcii.md](mapa-funkcii.md).
3. Po druhom potvrdení (raz po reštarte hry) zmeň stav na OVERENÉ a dopíš dátum.
4. Ak niečo nevyšlo, zapíš to do [slepe-ulicky.md](slepe-ulicky.md) aj s dôvodom.

Do bázy nepatria súbory hry, ich časti ani dlhé výpisy kódu hry. Stačí adresa, pár bajtov na kontrolu a popis.
