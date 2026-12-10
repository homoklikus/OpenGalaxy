# Interfejs (I6) – inspiracje

`inspiracja-biblioteka.png` – wzór od właściciela projektu (2026-12-10):
- lewy pasek: Strona główna, Biblioteka, Sklep, Zainstalowane, Pobieranie, Znajomi, Ustawienia; u góry wyszukiwarka (Ctrl+K), powiadomienia, konto;
- baner „Polecane” z przyciskami Graj / Pokaż w bibliotece;
- „Twoja biblioteka”: licznik gier i zainstalowanych, sortowanie, siatka/lista, filtry (Wszystkie, Zainstalowane, Niezainstalowane, Aktualizacje, gatunki);
- kafelki z okładką, stanem (Zainstalowana / Niezainstalowana / Aktualizacja), rozmiarem i wersją, przyciskiem Graj albo Pobierz;
- prawy panel gry: grafika, znaczniki (Własność z GOG, Bez DRM, Dostępna offline), Graj z menu (zadania, runner, system),
  Sprawdź pliki, Zarządzaj; status, wersja, rozmiar, ostatnio grano, czas gry; zapisy w chmurze (stan, ostatnia synchronizacja); opis i tagi.
Ciemny motyw, akcent fioletowo-niebieski. Dane do każdego elementu daje już og-core (biblioteka, instalacja, uruchamianie, chmura, czas gry).

## Pozostałe ekrany (2026-12-10, projekt właściciela przygotowany w ChatGPT)
- `logowanie.png` – ekran powitalny z logowaniem. **Uwaga:** OpenGalaxy nie zbiera hasła we własnym formularzu.
  GOG loguje przez OAuth na login.gog.com (z 2FA i captchą), więc w tym miejscu osadzimy stronę logowania GOG
  (jak GOG Galaxy) albo otworzymy przeglądarkę i przejmiemy `code=`. „Wpisz kod weryfikacyjny” = wklejenie adresu/kodu
  (`og login --kod`), „Kontynuuj offline” = uruchamianie zainstalowanych gier bez sieci (już działa w `og graj`).
- `gra-szczegoly.png` – strona gry: Zainstaluj (z wyborem systemu), Graj, Sprawdź pliki, Zarządzaj, Instalator offline,
  osiągnięcia z postępem (`og osiagniecia`), zapisy w chmurze, karty DLC / dodatki / dziennik zmian / społeczność.
- `pobieranie.png` – kolejka pobierania (wstrzymaj/wznów/kolejność), weryfikacja, ukończone, wykres prędkości, pamięć,
  automatyczne aktualizacje, przechowywanie instalatorów offline, harmonogram limitu prędkości.
- `ustawienia.png` – ogólne, pobieranie, chmura, instalacja, aktualizacje, interfejs, konto, prywatność, informacje.
  **Zmiana względem projektu:** bez przełącznika „Wysyłaj anonimowe statystyki użycia” – OpenGalaxy nie wysyła telemetrii.
  W sekcji Prywatność: obecność dla znajomych, zgłaszanie czasu gry, chmura, SDK (`og prywatnosc`).
- Aktualizacje samego OpenGalaxy: z wydań na GitHubie (repozytorium zakłada właściciel).
