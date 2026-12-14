<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo-pl.png">
    <img alt="OpenGalaxy – Klient GOG dla Linuksa" src="docs/logo-pl-jasne-tlo.png" width="520">
  </picture>
</p>

# OpenGalaxy

Natywny klient GOG dla Linuksa, odtworzony na podstawie analizy GOG Galaxy 2.1 w czystym pokoju – sam klient działa bez Wine
i nie wysyła żadnej telemetrii.

> **OpenGalaxy to nieoficjalny klient tworzony przez społeczność.** Nie jest powiązany z GOG sp. z o.o., sklepem GOG
> ani CD PROJEKT, nie jest przez nie wspierany ani zatwierdzony. „GOG” i „GOG Galaxy” są znakami towarowymi ich właścicieli.
> Potrzebujesz własnego konta GOG; OpenGalaxy daje dostęp wyłącznie do gier, które posiadasz, a zakupy zawsze odbywają się na gog.com.

English version: [README.md](README.md).

## Zrzuty ekranu

Zrzuty pokazują angielską wersję interfejsu; po polsku wygląda tak samo.

<table>
  <tr>
    <td><img src="docs/screenshots/login.png" alt="Ekran logowania"></td>
    <td><img src="docs/screenshots/store.png" alt="Sklep GOG"></td>
  </tr>
  <tr>
    <td align="center">Ekran logowania</td>
    <td align="center">Sklep GOG</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/store-details.png" alt="Sklep ze szczegółami gry"></td>
    <td><img src="docs/screenshots/settings.png" alt="Ustawienia"></td>
  </tr>
  <tr>
    <td align="center">Szczegóły gry</td>
    <td align="center">Ustawienia</td>
  </tr>
</table>

## Pobieranie

Najnowsza wersja jest w [Releases](https://github.com/homoklikus/OpenGalaxy/releases):

- **AppImage (wersja przenośna)** – `chmod +x OpenGalaxy-x86_64.AppImage` i uruchom. W środku jest też narzędzie
  wiersza poleceń: `./OpenGalaxy-x86_64.AppImage og --help`. Wszystko, co zapisuje AppImage, zostaje w katalogu,
  w którym leży plik: `config/`, `cache/`, `data/` (prefiksy Wine), `Games/` (domyślny katalog gier)
  i `Installers/`, więc najlepiej trzymać go w osobnym folderze. Do menu aplikacji dodaje się tylko po
  uruchomieniu z `--integracja`.
- **tar.gz** – programy `opengalaxy` i `og` do zwykłej instalacji w standardowych katalogach XDG.
  Pusty plik `portable` obok nich włącza ten sam przenośny układ katalogów.

Wymaga glibc 2.35 lub nowszej (Ubuntu 22.04, Debian 12, Fedora 36 i nowsze) oraz fontconfig; gry na Windows
potrzebują Wine lub Protona.

## Możliwości

- **Konto**: logowanie na stronie GOG (OpenGalaxy nigdy nie widzi hasła), odświeżanie tokenów, tryb offline.
- **Biblioteka**: wszystkie posiadane gry (GOG i podłączone platformy) z okładkami, gry ukryte, czas gry i data ostatniej gry.
- **Instalacja** z wyborem wersji dla każdej gry – Linux (instalator offline MojoSetup, rozpakowany bez uruchamiania skryptu),
  Windows albo macOS (content-system v2, pliki identyczne z instalacją przez GOG Galaxy); aktualizacje pobierają tylko
  zmienione pliki, a gdy GOG ma łatki binarne (xdelta3) – tylko różnice, jak GOG Galaxy; sprawdzanie i naprawa plików; odinstalowanie, które zostawia zapisy gry; starsze buildy na życzenie.
- **Granie**: runnery jak w Lutrisie – systemowe Wine, runnery Lutrisa, Proton ze Steama/Flatpaka, GE-Proton (domyślny), umu;
  osobny prefiks dla każdej gry; gamemode i MangoHud; gry DOS przez systemowy DOSBox z konfiguracją GOG.
- **Czas gry** zgłaszany do GOG dokładnie tak jak w GOG Galaxy (pełne minuty na sesję, kolejka w trybie offline).
- **Zapisy w chmurze**: synchronizacja w obie strony zgodna z GOG Galaxy, przed grą i po niej; nic nie jest kasowane,
  przy konflikcie zostają oba pliki.
- **Osiągnięcia, statystyki i tabele wyników**: wbudowany zamiennik usługi komunikacyjnej Galaxy (port 9977), dzięki któremu gry korzystające
  z SDK GOG Galaxy działają pod Wine/Protonem; strona gry pokazuje najlepszych graczy w każdej tabeli i Twoje miejsce.
- **Znajomi**: status, w co grają, powiadomienia na żywo (serwer powiadomień GOG).
- **Pobieranie**: jedna kolejka instalacji, aktualizacji i sprawdzania plików z pauzą, anulowaniem i zmianą kolejności;
  limit prędkości, opcjonalnie tylko w wybranych godzinach (np. 22:00–08:00); automatyczne aktualizacje gier (do włączenia);
  oficjalne instalatory offline (`setup_*.exe` + `.bin`, `.sh`, `.pkg`) pobierane ze sprawdzeniem sumy MD5.
- **Kopia instalatorów**: zakładka, która trzyma instalatory offline wszystkich posiadanych gier na Twoim dysku
  (np. zewnętrznym) – Windows, Linux i/lub macOS, w Twoim języku, z posiadanymi DLC i dodatkami (podręczniki, muzyka).
  Pokazuje, których kopii brakuje lub które są nieaktualne, kopiuje całą bibliotekę jedną kolejką, starsze wersje
  instalatorów podmienia dopiero po sprawdzeniu nowych i potrafi ponownie sprawdzić każdy plik sumą MD5 od GOG. Kopia
  jest na własny użytek: instalatory nadal chronią prawa autorskie i umowa użytkownika GOG, więc nie udostępniaj ich innym.
- **Sklep**: katalog GOG z cenami w Twojej walucie, promocje, bestsellery, nowości, filtry gatunków i wyszukiwanie;
  posiadane gry są oznaczone, listę życzeń można edytować; zakup finalizujesz na gog.com w przeglądarce.
- **Czat** ze znajomymi: rozmowy, wysyłanie wiadomości, liczniki nieprzeczytanych, odświeżanie na żywo.
- **Interfejs**: biblioteka z polecanymi grami, filtrami gatunków, widokiem siatki i listy oraz panelem gry; strony gier
  ze zrzutami ekranu, DLC i dziennikiem zmian; strony pobierania, znajomych i ustawień; zasobnik systemowy; język polski i angielski.
- **Prywatność**: zero telemetrii; obecność („gra w …”) domyślnie wyłączona; zgłaszanie czasu gry, zapisy w chmurze
  i usługę SDK można wyłączyć. Usługa SDK (port 9977) działa tylko w czasie gry uruchomionej przez OpenGalaxy,
  obsługuje wyłącznie programy tego samego użytkownika i wydaje token tylko tej grze.

## Użycie

Wymagania: Rust (stable), pulpit linuksowy. Opcjonalnie: Wine lub Proton (gry z Windows), DOSBox (linuksowe wydania gier DOS).

```sh
./opengalaxy                  # interfejs graficzny (Slint); przy pierwszym uruchomieniu się zbuduje
./og                          # wiersz poleceń: stan i lista poleceń
./og login                    # logowanie przez przeglądarkę
./og biblioteka               # biblioteka
./og systemy <gra>            # dostępne wersje (linux / windows / osx)
./og zainstaluj <gra> --system linux|windows|osx
./og instalator <gra> --system windows    # oficjalny instalator offline ze sprawdzeniem MD5
./og graj <gra>               # uruchomienie gry; --runner, --gamemode, --mangohud
./og aktualizacje / aktualizuj / sprawdz / odinstaluj
./og chmura <gra>             # zapisy w chmurze
./og osiagniecia <gra>        # osiągnięcia
./og znajomi / powiadomienia / nasluchuj
./og czat [<znajomy> [--wyslij "…"]]
./og sklep [<fraza>] [--promocje]
./og prywatnosc               # ustawienia prywatności
./og wyniki <gra> [--tablica <klucz>]  # tabele wyników gry: najlepsze wpisy i Twoje miejsce
./og kopia                    # stan kopii instalatorów wszystkich gier; --wszystkie kopiuje całą bibliotekę
./og kopia <gra> --weryfikuj  # sprawdza pliki kopii gry (rozmiar i MD5)
./og limit 5 --godziny 22-8   # limit prędkości (MB/s), opcjonalnie tylko w wybranych godzinach
./og aktualizacje --auto tak  # automatyczne aktualizacje gier w interfejsie graficznym
```

Grę można podać jako id produktu, klucz `gog_` albo fragment tytułu. Dane są w `~/.config/opengalaxy`
(tokeny, uprawnienia 0600), `~/.local/share/opengalaxy` (prefiksy, sesje) i `~/.cache/opengalaxy`.
Interfejs graficzny jest po polsku i po angielsku (Ustawienia → Język; domyślnie według języka systemu).
Polecenia i komunikaty `og` są na razie po polsku.
Przy pierwszym uruchomieniu klient instaluje swoją ikonę i wpis w menu aplikacji w profilu użytkownika
(`opengalaxy --integracja` robi tylko to).

## Układ repozytorium

| Ścieżka | Zawartość |
|---|---|
| `crates/og-core` | biblioteka rdzenia: konto, biblioteka, instalacja i aktualizacje, uruchamianie, zapisy w chmurze, usługa SDK, powiadomienia |
| `crates/og-cli` | narzędzie wiersza poleceń `og` |
| `crates/og-ui` | klient graficzny `opengalaxy` (Slint) |
| `analysis/` | notatki o protokołach i API z analizy GOG Galaxy, narzędzia do dekodowania |
| `lab/` | laboratorium testowe: oryginalny klient pod Wine, serwer testowy MCP, skrypty Fridy (nagrania nigdy nie trafiają do repozytorium) |
| `proto/gog_protocols` | definicje protobuf GOG Galaxy autorstwa Yepoleba (CC0), używane tam, gdzie pliki binarne nie zawierają deskryptorów |
| `tools/galaxy-service` | mała atrapa usługi Windows, której SDK GOG oczekuje w prefiksie gry |

## Jak powstał

GOG Galaxy 2.1.13.83 został uruchomiony w laboratorium pod Wine i obserwowany: frontend webowy przez protokół Chrome DevTools,
natywny ruch TLS przez zaczepy Fridy, kanał SDK na porcie 9977 i lokalne bazy danych. Każda funkcja OpenGalaxy jest sprawdzana
z oryginalnym klientem (te same zapytania, te same pliki na dysku). Zewnętrznych źródeł użyto tylko tam, gdzie analiza
utknęła: schemat protobuf (gog_protocols, CC0) i, pomocniczo, projekt Comet.

## Licencja

GPL-3.0-or-later, zobacz [LICENSE](LICENSE). `proto/gog_protocols` – CC0.
