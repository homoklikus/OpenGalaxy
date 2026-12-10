# OpenGalaxy

Natywny (Linux) klient GOG odtwarzający funkcje GOG Galaxy 2 – bez Wine i bez telemetrii.

## Struktura

| Katalog | Zawartość |
|---|---|
| `crates/og-core` | rdzeń: konto GOG (OAuth), klient usług, biblioteka, … |
| `crates/og-cli` | narzędzie `og` – testy bramek roadmapy z wiersza poleceń |
| `analysis/` | wyniki rozbioru GOG Galaxy 2.1.13.83 (specyfikacje, katalogi API i mostu, narzędzia) |
| `lab/` | laboratorium: oryginalny klient pod Wine, serwer MCP `opengalaxy-test`, Frida (nie w repozytorium: prefiks, nagrania) |

Stos: Rust (rdzeń + CLI), interfejs później w Slint. Licencja: GPL-3.0-or-later.

## Użycie (stan obecny)

```
cargo build --release
./target/release/og login        # logowanie przez przeglądarkę, wklejasz adres z code=
./target/release/og status
./target/release/og ja
./target/release/og biblioteka   # lista posiadanych gier jak w GOG Galaxy
```

Tokeny: `~/.config/opengalaxy/konto.json` (prawa 0600).

## Prywatność

OpenGalaxy nie łączy się z usługami telemetrii GOG (`insights-collector`, `galaxy-client-reports`, `galaxy-log*`).

## Interfejs graficzny

`./opengalaxy` – buduje (gdy trzeba) i uruchamia interfejs (Slint): logowanie przez stronę GOG, biblioteka z okładkami,
filtry i wyszukiwanie, panel gry (Graj, instalacja z wyborem systemu, Sprawdź pliki, Aktualizuj, Odinstaluj, runner Wine/Proton,
czas gry, zapisy w chmurze, osiągnięcia), Pobieranie z postępem, Znajomi z powiadomieniami na żywo, Ustawienia prywatności.
Wzory ekranów: `docs/ui`. Wiersz poleceń: `./og`.
