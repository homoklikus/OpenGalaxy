# OpenGalaxy – notatki z analizy

## Instalacja (2026-12-09)

- `GOG_Galaxy_2.0.exe` (986 672 B, sha256 10514a57…b118): webinstaller GOG, UPX, podpis GOG Sp. z o.o.,
  pobiera przez `URLDownloadToFileW`.
- Webinstaller czyta `https://remote-config.gog.com/components/webinstaller?component_version=2.0.0`
  (kopia w `installer/remote-config-webinstaller-*.json`) i ściąga pełny instalator offline.
- `installer/setup_galaxy_2.1.13.83.exe`: 342 474 400 B, MD5 625f52b216b349daa852683fb45b7c73 (zgodne);
  CDN: `gog-cdn-fastly.gog.com/open/galaxy/client/…`.
- Format: **Inno Setup 7.0.2** (dane 7.0.0.3): innoextract 1.9 go nie obsługuje, 7z tylko rozkłada sekcje PE.
  Instalacja: Wine 10.0, prefiks `lab/prefix` (win64, win10), `/VERYSILENT`, log `lab/prefix/drive_c/galaxy_setup.log`.
- Cel: `C:\Program Files\GOG Galaxy` (64-bit, 1011 plików, 371 MB). Po instalacji instalator uruchamia
  `GalaxyClient.exe /firstRun /installationSource=usedefault`.

## Architektura klienta 2.1.13.83 (pierwsze spojrzenie)

- UI: **Qt6 + QtWebEngine** (Qt6WebEngineCore.dll, QtWebEngineProcess.exe), wcześniej był CEF.
  Front webowy w `web/` (54 MB: main.html, client.css, vendor.js, login.js, overlay.js, settingsWindow.js,
  locales/ z pl-PL…) → najcenniejsze źródło wiedzy o API.
- Rdzeń natywny: GalaxyClient.exe, GalaxyClientService.exe (usługa), Notifications Renderer, CrashReporter.
- Biblioteki: POCO (Net/NetSSL/JSON/Data/SQLite), OpenSSL 1.1, libcurl, protobuf, sqlite, xdelta3, quazip,
  Boost, breakpad, Python 3 (`python/`, `plugin_runner.py`, `plugins/`: integracje Galaxy 2.0).

## Uruchamianie pod Wine (lab)

- Czarne okno = problem Qt RHI na D3D pod Wine. Działa: `QSG_RHI_BACKEND=opengl`, `QT_OPENGL=desktop`
  (+ `QTWEBENGINE_CHROMIUM_FLAGS=--no-sandbox`). Ustawione w `lab/mcp/config.json`.
- `QTWEBENGINE_REMOTE_DEBUGGING=127.0.0.1:9222` jest respektowane (klient sam dodaje `--remote-allow-origins=*`)
  → narzędzia `cdp_*` serwera MCP.
- Pierwsze uruchomienie po `wineserver -k` po cichu nie startuje klienta, drugie działa.
- Klient ignoruje proxy (rejestr IE, `--proxy-server`): mitmproxy nic nie łapie, ani z części web, ani natywnej.

## Logowanie

- Okno `web/login.html` z iframe `https://auth.gog.com/auth?client_id=46899977096215655&redirect_uri=https://embed.gog.com/on_login_success?origin=client&response_type=code`
  (+ `layout=galaxy`), Cloudflare Turnstile.
- Refresh token: rejestr `HKCU\Software\GOG.com\Galaxy\refreshToken` (przed zalogowaniem brak → formularz).

## Architektura front ↔ natywny klient (kluczowe dla OpenGalaxy)

- `web/main.html` + `client.js` (webpack, Angular, 3.8 MB) + `vendor.js`. Front NIE woła API GOG sam
  (poza obrazkami z images*.gog-statics.com / images.gog.com).
- Most: **QWebChannel** (`qt.webChannelTransport`), obiekty:
  - `http`: `get/post/put/delete_/patch(QUrl url, QVariantMap headers, QVariant body, QString priority, uint32 timeoutMs[, bool])`
    → natywny klient wykonuje zapytanie z autoryzacją; wynik sygnałem
    `responseReceived(uint64 id, QMap headers, QVariant body, QVariant status)`.
  - `legacy`: `sendToClient(QString json)` (front→natywny), sygnał `nativeCommandReceived(QString json)` (natywny→front),
    format `{"Command": "...", "Arguments": {...}}`, np. `GalaxyUpdateStateChange {state: in_progress|finished_no_update}`.
  - `application` (finalizeSetup, frontendLoadFinished, quit…), `applicationWindow` (regiony przeciągania okna, maska),
    `galaxyInitData`.
- Globalne: `galaxyInitData`, `galaxylog`, `registerCallbackWithNative`, `sendToClient`, `gogEventBus`.
- Przykład: `GET https://embed.gog.com/user/wishlist-available-only.json` → `{"wishlist":{"<productId>":true,…},"checksum":"…"}`.

## Powiadomienia (front, bezpośrednio)

- `wss://notifications-pusher.gog.com`, ramki binarne protobuf (base64 w CDP). Pierwsza ramka: auth z `Bearer <access_token>`,
  potem subskrypcje tematów: `friends`, `presence`, `external_accounts`, `external_users`, `chat`, `chat:removed`,
  `user_notification(:consumed|:removed)`, `announcement(:consumed|:removed)`, `dreamlist(:consumed|:removed)`.

## Inne hosty widziane w logach/kodzie

gamesdb.gog.com/platforms/gog/external_releases/{id}, presence.gog.com/users/{id}/status, sso.gog.com/session/relogin,
embed.gog.com/api/news, insights-collector.gog.com (telemetria), reviews.gog.com/v1/products/, cloudstorage.gog.com/v2/users/,
galaxy-game-news.gog.com, sections.gog.com, remote-config.gog.com.

## Usługi lokalne

- GalaxyClient ↔ GalaxyClientService: TCP na 127.0.0.1, wiadomości typowane (np. 20, 29, 31) z numerem sekwencji;
  serwis weryfikuje ścieżkę procesu nadawcy („trusted client”).
- Dodatkowo: CommunicationService (GalaxyCommunication.exe), DesktopNotifications, GalaxyUpdater (redists w ProgramData).

## Sesja 2 (2026-12-09, po zalogowaniu)

### „Pusta biblioteka” – przyczyna
- Przeładowanie `main.html` (np. przez DevTools) zostawia front bez stanu biblioteki: natywny klient wysyła
  `galaxyInitData` + `GamesPiecesData` tylko przy pierwszym załadowaniu frontu. Po restarcie klienta: **103 posiadane gry**.
  ⇒ Nigdy nie przeładowywać main.html w labie; w OpenGalaxy front musi umieć odtworzyć stan (pull, nie tylko push).

### galaxyInitData (QObject, właściwości)
- `endpoints`: Api=api.gog.com, Auth=auth.gog.com, Catalog=catalog.gog.com, Chat=chat.gog.com,
  ExternalAccounts=external-accounts.gog.com, ExternalUsers=external-users.gog.com, GalaxyPromos=galaxy-promos.gog.com,
  Gameplay=gameplay.gog.com, Gog=embed.gog.com, GogGalaxyStoreApi=api.gogalaxy.com, LandingPages=landing-pages.gog.com,
  Library=galaxy-library.gog.com, Login=login.gog.com, MarketingSections=marketing-sections.gog.com,
  Notifications=notifications.gog.com, Presence=presence.gog.com, Recommendations=recommendations-api.gog.com,
  Redeem=redeem.gog.com, RemoteConfigurationHost=remote-config.gog.com, Users=users.gog.com
- `environment`=prod, `connectedPlatforms`=["steam"], `os`, `osVersion`, `inSingleGameMode`, `loggingLevel`,
  `installationSource`, `instantLicenseGames`/`instantLicenseGrks`, `driverVersions`, `friendsRecentPlaySessions`,
  `initialGameReleaseKeys` = {installedGameReleaseKeys, ownedGameReleaseKeys, subscribedGameReleaseKeys},
  `settingsData` (54 klucze: featureCloudSaves, featureOverlay, defaultInstallPath, languageCode, notif*, bandwidth*, …), `user`.
- GRK (game release key) = `<platforma>_<id>`: `gog_1744178250`, `steam_214490`, `xboxone_…`, `psn_CUSA…`, `uplay_…`, `humble_…`.

### Model danych gry: GamesPiecesData (natywny → front, `legacy.nativeCommandReceived`)
`{"Command":"GamesPiecesData","Arguments":{"<grk>":{"<typ kawałka>":{…}}}}`, kawałki przychodzą przyrostowo.
Typy: allGameReleases, currentGameSession, currentVersion, errors, featureSettings, media, originalImages, summary,
changelog, friendsOwning, goodies, includedInProducts, localizations, myAchievements, myFriendsActivity, productLinks,
storeImages, storeProductState, preferredLocalization, storeFeatures, storeMedia, storeOsCompatibility, storeTags,
availableOperations (np. install/changeBranch/importFolder + unavailableOperations z powodem), availableFeatures
(cloudSaves, overlay, changeBuild, changeDlcs, changeBranch, changeLanguage…).
Obrazy: `https://images.gog.com/<hash>{formatter}.{ext}?namespace=gamesdb` (formatter np. `_glx_vertical_cover`, `_glx_square_icon_v2`).
Inne polecenia natywne: `GalaxyUpdateStateChange`, `ActivityFeed` (`{"content":"{\"items\":[{type: PLAYTIME_MILESTONE,…}]}"}`).

### Zapytania HTTP zlecane przez front (`http.get(url, headers, body, priority, timeoutMs, bool)`)
- `embed.gog.com/user/data/games`, `embed.gog.com/user/wishlist-available-only.json`, `embed.gog.com/cart?galaxy_cart_counter`
- `reviews.gog.com/v1/products/{id}/reviews`
- `recommendations-api.gog.com/v1/dlcs/{id}?user_id=&currency=PLN&country_code=PL&limit=10`
- `recommendations-api.gog.com/v1/recommendations/similar/{id}?user_id=&currency=&country_code=&limit=10`
- `get()` zwraca id zapytania; odpowiedź sygnałem `http.responseReceived(id, headers, body, status)`.
- `http.requestReceived` i `legacy.frontendCommandReceived` mają argumenty typów nieserializowalnych do JS (przychodzą jako null).
- Front → natywny: globalne `window.sendToClient` (podsłuchane od 21:53); `registerCallbackWithNative = fn => legacy.nativeCommandReceived.connect(fn)`.

### Natywny klient sam (nie przez front)
- gamesdb.gog.com/platforms/gog/external_releases/{id} (z przekierowaniem przez sso.gog.com/session/relogin),
  presence, gameplay (game pieces), galaxy-library, cfg.gog.com/changelogs/8/master/2.1.13/<lang>.html.zip, insights-collector (telemetria).

### Lab – praktyka
- Kliknięcia X11 bywają gubione w pulpicie wirtualnym; pewniejsze: `cdp_metoda Input.dispatchMouseEvent`
  (współrzędne CSS = zrzut − przesunięcie okna, tu y−50) albo `el.click()` przez `cdp_js`.

## Czy GOG ma oficjalne API? (przegląd 2026-12-09)

- Publicznego, udokumentowanego API sklepu/biblioteki dla klientów firm trzecich: **brak**. OAuth tylko z client_id oficjalnego klienta
  (46899977096215655); prośby społeczności o oficjalne API trwają od lat.
- Oficjalne, ale nie to, czego potrzebujemy:
  - GOG GALAXY SDK (docs.gog.com/galaxyapi) – dla deweloperów gier, dostęp dla partnerów.
  - galaxy-integrations-python-api (github.com/gogcom) – API wtyczek integracji Galaxy 2.x (w kliencie: `python/`, `plugins/`).
- Nieoficjalne, do wykorzystania (sprawdzić licencje przed kopiowaniem kodu):
  - gogapidocs.readthedocs.io (Yepoleb) – dokumentacja API strony i Galaxy (auth, api.gog.com/products, v2/games…), częściowo nieaktualna.
  - comet (github.com/imLinguin/comet, Rust) – implementacja Communication Service dla SDK w grach (osiągnięcia, statystyki,
    rankingi), zintegrowana z Heroic. Licencja: GPL-3.0 wg GitHub (mirror SourceForge podaje Apache 2.0 – zweryfikować).
  - Heroic Games Launcher (gogdl – pobieranie/instalacja, content-system), Minigalaxy, lgogdownloader – do sprawdzenia.
- Wniosek: nie budujemy od zera auth/pobierania/SDK; nasz wkład = odtworzenie warstwy Galaxy 2 (game pieces, biblioteka
  multiplatformowa, gameplay, znajomi/czat/presence, notifications-pusher) – tego nie dokumentuje nikt.

## Sesja 3 – rozbiór (2026-12-09 22:00–22:20)

### Składniki (inwentarz)
- `Program Files/GOG Galaxy`: GalaxyClient.exe (15 MB, Qt6 + QtWebEngine 147 MB), GalaxyClientService.exe (usługa uprzywilejowana),
  GOG Galaxy Notifications Renderer.exe, CrashReporter.exe, POCO (Net/NetSSL/JSON/Data/SQLite/Zip/Xml/Util), OpenSSL 1.1 (PE),
  sqlite, xdelta3 (łatki), quazip, Python 3.13 osadzony (`python/`, `plugin_runner.py`), wtyczki `plugins/GalaxyPluginEpic`, `GalaxyPluginXbox`.
- `ProgramData/GOG.com/Galaxy/redists`: **GalaxyCommunication.exe** (11 MB – usługa dla SDK w grach), GalaxyUpdater.exe,
  `overlay/GalaxyOverlay.exe` (CEF/libcef!), `peer/msvc-15..18/GalaxyPeer(64).dll` (biblioteka SDK wstrzykiwana do gier, RakNet).
- W procesie GalaxyClient.exe (z mapowań): qt6network, poconet, libcrypto-1_1 (bez libssl!), winhttp, wininet, secur32 → GnuTLS hosta.

### Protobuf – ŚCIANA (statycznie)
- Wszystkie binarki: **protobuf-lite 21.8** (conan) → brak FileDescriptorProto w plikach. `analysis/tools/extract_proto.py` gotowe,
  ale nic nie znajduje. Zostają tablice nazw enumów (MessageType):
  - SDK↔GalaxyCommunication: AUTH_INFO_*, LIBRARY_INFO_*, GET/UNLOCK/CLEAR_USER_ACHIEVEMENT*, GET/UPDATE/DELETE_USER_STAT*,
    *_LEADERBOARD*, START_GAME_SESSION_*, START_OVERLAY_SESSION_*, *_STORAGE_SYNCHRONIZATION_* (+ PROGRESS/SUCCESS/FAILURE_NOTIFICATION),
    SHARE_FILE_*, GET_USER_TIME_PLAYED_*, CONFIGURE_ENVIRONMENT_*, GAME_JOIN_REQUEST_NOTIFICATION, OVERLAY_STATE_CHANGE_NOTIFICATION, AUTH_STATE_CHANGE_NOTIFICATION
  - Overlay: ACCESS_TOKEN_REQUEST/RESPONSE, NOTIFY_ACHIEVEMENT_UNLOCKED, OVERLAY_INITIALIZATION_NOTIFICATION, SHUTDOWN
  - Pusher (wss notifications-pusher): AUTH_REQUEST/RESPONSE, SUBSCRIBE_TOPIC_REQUEST/RESPONSE, MESSAGE_FROM_TOPIC
  - Status: OK, ACCEPTED, BAD_REQUEST, UNAUTHORIZED, FORBIDDEN, NOT_FOUND, CONFLICT, INTERNAL_ERROR, NOT_IMPLEMENTED, UNAVAILABLE
- Dalej: pola z nagranych ramek (dekodowanie bez schematu) + tabele parsowania TcParseTable w Ghidrze; zewnętrznie: .proto z comet.

### Ruch natywny
- Klient respektuje proxy WinHTTP tylko z `Internet Settings\Connections\DefaultConnectionSettings` (binarnie) – wtedy idzie przez mitm,
  ale **przypina CA** (własna lista w QSslConfiguration): „issuer certificate could not be found” mimo CA w magazynie Root Wine. ŚCIANA dla mitm.
  Pliki: `C:\og_proxy_on.reg` / `C:\og_proxy_off.reg` (domyślnie WYŁĄCZONE).
- **Działa: Frida (REA) na GnuTLS hosta** – `lab/frida/tls_tap.js` (gnutls_record_send/recv + SSL_write/read z PE przez ręczne
  parsowanie eksportów, konwencja Win64). Jawny tekst HTTP/1.1 z Qt/schannel.
  - REA: `start_frida_session` działa, ale `load_frida_script`/`close_frida_session` gubią session_id → używać `instrument_with_frida` (≤60 s).
- Przykład: `POST https://presence.gog.com/users/{uid}/status` body `{"application_type":"GOG Galaxy","force_update":false,"presence":"online","version":"2.1.13.83"}` → 204.
  Nagłówki natywne: `User-Agent: GOGGalaxyClient/2.1.13.83 (GOG Galaxy) <commit> (win10 64-bit, x86_64 architecture (0x8664))`,
  `X-Instance: <clientInstanceId z config.json>`, `X-Visit: <uuid sesji>`, `X-Schedule-Time`, `X-Send-Time`, `If-None-Match`, `Accept-Language: en-US,*`.
- Inne zapytania natywne z logów: `cfg.gog.com/desktop-galaxy-client/config.json`, `remote-config.gog.com/components/galaxy_client?component_version=2.1.13`,
  `remote-config.gog.com/components/galaxy_plugins?component_version=2.1.13`, `insights-collector.gog.com/clients/46899977096215655/events`.
  Wewnętrzne „pullery”: GameTouchesPuller, GamePlayPiecesPuller, Prices puller.

### Kolejne kroki
1. Podsłuch od startu procesu (większość pobrań jest przy starcie): frida-gadget przez LD_PRELOAD dla procesów Wine albo szybkie podpięcie po starcie.
2. To samo dla GalaxyCommunication.exe / GalaxyClientService.exe (POCO + OpenSSL PE).
3. Dekoder protobuf bez schematu dla ramek pushera i IPC klient↔serwis.
4. Ghidra: GalaxyClient.exe – lista ścieżek API (stringi), tabele TcParseTable.

## Sesja 4 (2026-12-09 22:20–23:00)
- Narzędzia: REA 7.0.0 (z 6.8.0; `frida@17.23.2` dopisane jawnie do package.json – REA 7 ma je jako opcjonalne i npm je pominął),
  Ghidra 12.2 (z 12.1.4) w `claude_desktop_config.json` (kopia `.bak-20261209-2223`). Działa po restarcie aplikacji Claude.
- `LD_PRELOAD` + frida-gadget NIE działa dla procesów PE (preloader Wine) – działa tylko w wineserverze.
- Zamiast tego **`lab/frida/watcher.cjs`**: co 50 ms szuka nowych procesów GOG i podpina `gadget_tls.js` (1–2 s po starcie).
  Uruchamiany automatycznie przez `klient_uruchom` (config `node`). Zapis: `lab/mcp/siec/frida-tls-<exe>-<pid>.jsonl`.
- **Blokada telemetrii** (w `gadget_tls.js`): `insights-collector`, `galaxy-client-reports`, `galaxy-logs-collector`, `galaxy-log` (.gog.com)
  → getaddrinfo/gethostbyname dostaje `zablokowane.invalid`; klient: Qt error 3 (HostNotFound), działa normalnie.
- `analysis/tools/frida_http.py` składa strumienie TLS w pary HTTP (chunked + gzip) → `analysis/api/probki/` (gitignore, dane konta).
  Wynik: 284 pary. Specyfikacja: `analysis/api/SPECYFIKACJA_RDZENIA.md`.
- Biblioteka: galaxy-library 180 wydań (176 gog + 4 steam) → gamesdb `type` game/dlc → 103 gry w kliencie.
- Roadmapa: artefakt „OpenGalaxy — postęp roadmapy”, dane `analysis/roadmap/etapy.json` (+ liczniki.json) – aktualizować po każdej sesji.
