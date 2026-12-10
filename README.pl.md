<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo-pl.png">
    <img alt="OpenGalaxy – Klient GOG dla Linuksa" src="docs/logo-pl-jasne-tlo.png" width="520">
  </picture>
</p>

# OpenGalaxy

Natywny klient GOG dla Linuksa, odtworzony na podstawie analizy GOG Galaxy 2.1 – sam klient bez Wine, bez telemetrii.

> Projekt niezależny, niezwiązany z GOG sp. z o.o. ani CD PROJEKT. „GOG” i „GOG Galaxy” są znakami towarowymi ich właścicieli.
> Potrzebujesz własnego konta GOG; OpenGalaxy daje dostęp tylko do posiadanych gier.

English: [README.md](README.md).

## Możliwości

- **Konto**: logowanie na stronie GOG (OpenGalaxy nie widzi hasła), odświeżanie tokenów, tryb offline.
- **Biblioteka**: wszystkie posiadane gry z okładkami, czasem gry i datą ostatniej gry.
- **Instalacja** z wyborem wersji: Linux (instalator MojoSetup rozpakowany bez uruchamiania skryptu), Windows albo macOS
  (content-system v2, pliki identyczne z GOG Galaxy); aktualizacje pobierają tylko zmienione pliki; sprawdzanie i naprawa plików;
  odinstalowanie zostawia zapisy; starsze buildy na życzenie.
- **Granie**: runnery jak w Lutrisie – systemowe Wine, runnery Lutrisa, Proton ze Steama/Flatpaka, GE-Proton (domyślny), umu;
  prefiks na grę; gamemode i MangoHud; gry DOS przez systemowy DOSBox z konfiguracją GOG.
- **Czas gry** zgłaszany do GOG jak w GOG Galaxy.
- **Zapisy w chmurze** w obie strony, zgodne z GOG Galaxy; nic nie jest kasowane, konflikty zachowują oba pliki.
- **Osiągnięcia i statystyki**: wbudowany zamiennik usługi komunikacyjnej Galaxy (port 9977) dla gier z SDK GOG pod Wine/Protonem.
- **Znajomi**: status, w co grają, powiadomienia na żywo.
- **Prywatność**: zero telemetrii; obecność („gra w …”) domyślnie wyłączona.

## Użycie

```sh
./opengalaxy        # interfejs graficzny (Slint)
./og                # wiersz poleceń: stan i lista poleceń
```

Szczegóły poleceń: `./og --help`. Analiza protokołów: `analysis/`. Wzory ekranów: `docs/ui`.

## Licencja

GPL-3.0-or-later (plik LICENSE). `proto/gog_protocols` – CC0.
