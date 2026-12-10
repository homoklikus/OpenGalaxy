# opengalaxy-test — serwer MCP laboratorium OpenGalaxy

Lokalny serwer MCP (Python 3, bez zależności) do analizy oryginalnego klienta
GOG Galaxy pod Wine. Działa w Twoim systemie (pełna sieć, Twoje wine, X11),
wszystko trzyma w katalogu projektu.

## Rejestracja w Claude desktop

Dopisz do `~/.config/Claude/claude_desktop_config.json` (sekcja `mcpServers`)
i zrestartuj aplikację:

```json
"opengalaxy-test": {
  "command": "python3",
  "args": ["<katalog repozytorium>/lab/mcp/opengalaxy_mcp.py"]
}
```

## Wymagania (opcjonalne, `info` pokazuje co jest)

| narzędzie | do czego | instalacja |
|---|---|---|
| wine (+ wineserver) | instalacja i uruchamianie klienta | już masz |
| xdotool, imagemagick (`import`) | klik/klawisze/zrzuty | `sudo apt install xdotool imagemagick` |
| innoextract / p7zip | rozpakowanie instalatora bez uruchamiania | `sudo apt install innoextract p7zip-full` |
| mitmproxy (`mitmdump`) | przechwyt ruchu HTTP(S) | `pipx install mitmproxy` |
| winetricks | ewentualne zależności | `sudo apt install winetricks` |

## Typowy przebieg

1. `info`
2. `instalator_pobierz` → `zadanie_stan` (MD5 sprawdzane z remote-config)
3. `instalator_rozpakuj` → `analysis/extracted/`
4. `prefiks_przygotuj` (np. `windows_wersja: "win10"`)
5. `siec_start` → `siec_certyfikat` (opcjonalnie)
6. `instalacja_uruchom` → `zrzut` / `klik` …
7. `klient_uruchom` (`przez_proxy: true`, `czekaj_s: 20`)
8. `siec_log`, `log` (`szukaj: "https?://"`), `zakoncz`, `siec_stop`

## Katalogi

- `installer/` — instalatory i kopie remote-config JSON
- `analysis/extracted/` — rozpakowane instalatory
- `lab/prefix/` — prefiks Wine (`prefiks_przygotuj od_nowa` przenosi stary, nie kasuje)
- `lab/mcp/logi`, `lab/mcp/zrzuty`, `lab/mcp/siec` — wyniki
- `lab/mcp/config.json` — nadpisania konfiguracji (`konfiguracja_ustaw`)
