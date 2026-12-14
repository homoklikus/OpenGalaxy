# Specyfikacja rdzenia (z nagrań GOG Galaxy 2.1.13.83)

Źródło: `probki/` (złożone przez `analysis/tools/frida_http.py` z nagrań Fridy, NIE commitować – dane konta).
Wszystkie zapytania natywne: HTTP/1.1, `Accept-Encoding: gzip, deflate`, ETag/`If-None-Match` (większość odpowiedzi 304 przy
drugim starcie – klient trzyma cache w `ProgramData/GOG.com/Galaxy/storage/etags.db`).

## Wspólne nagłówki klienta
| Nagłówek | Wartość |
|---|---|
| `Authorization` | `Bearer <access_token>` |
| `User-Agent` | `GOGGalaxyClient/2.1.13.83 (GOG Galaxy) <commit> (win10 64-bit, x86_64 architecture (0x8664))` |
| `X-Instance` | `clientInstanceId` z `ProgramData/GOG.com/Galaxy/config.json` (UUID instalacji) |
| `X-Visit` | UUID sesji klienta |
| `X-Schedule-Time`, `X-Send-Time` | data RFC 1123 zaplanowania / wysłania |
| `If-None-Match` | ETag z cache |
| `Accept-Language` | `en-US,*` |

## 1. Konto
- **Odświeżenie tokenu**: `GET https://auth.gog.com/token?client_id=46899977096215655&client_secret=<sekret klienta Galaxy>&grant_type=refresh_token&refresh_token=<rt>`
  → `{access_token, expires_in, token_type, scope, session_id, refresh_token, user_id, id_token}`.
  To samo robi GalaxyCommunication.exe niezależnie. Refresh token klient trzyma w rejestrze `HKCU\Software\GOG.com\Galaxy\refreshToken`.
- Logowanie: okno `login.html` → iframe `https://auth.gog.com/auth?client_id=46899977096215655&redirect_uri=https://embed.gog.com/on_login_success?origin=client&response_type=code&layout=galaxy` (Cloudflare Turnstile) → `code` → wymiana na tokeny (grant_type=authorization_code – do nagrania).
- **Profil**: `GET https://users.gog.com/users/{uid}` → `{id, username, created_date, avatar{small…sdk_img_184, menu_*}, is_employee, tags, email, roles, status, last_active_at, settings{allow_to_be_invited_by, allow_to_be_searched, use_two_step_authentication, …}, password_set, marketing_consent}`.
- **Dane sklepu**: `GET https://embed.gog.com/userData.json` → kraj, waluty, język, `checksum{games, wishlist, …}`, `updates{messages, pendingFriendRequests, unreadChatMessages, …}`, `walletBalance`, `purchasedItems`, `friends[]`.

## 2. Biblioteka (algorytm)
1. `GET https://galaxy-library.gog.com/users/{uid}/releases` → `{total_count, limit: 500, items[]}`; element:
   `{platform_id, external_id, origin, owned, owned_since, date_created, hidden, certificate, title?, tags?, my_rating?, …}`
   (u nas: 180 wydań = 176 gog + 4 steam, 1 ukryte; pola opisowe null – opis daje gamesdb).
2. Dla każdego wydania: `GET https://gamesdb.gog.com/platforms/{platform_id}/external_releases/{external_id}` →
   `{id, game_id, platform_id, external_id, type: game|dlc|…, parent_id, dlcs_ids, title{"*", "en-US", …}, sorting_title, summary,
   supported_operating_systems[], available_languages[], icon/logo{url_format}, game{type, visible_in_library, genres, themes,
   developers, publishers, releases[], screenshots, videos, artworks, vertical_cover/cover/background/horizontal_artwork/logo/icon{url_format}}}`.
   Klient wysyła ich ~180 równolegle przy starcie (cache ETag). Część przekierowuje przez `sso.gog.com/session/relogin?redirect_url=…` (ciasteczko sesji).
   **Ważne:** Galaxy wysyła do gamesdb `Authorization: Bearer …` oraz `X-Gog-Library-Cert: <certificate>` – to pole `certificate`
   (JWT) z elementu galaxy-library. Bez niego gamesdb zwraca 404 dla części wydań (u nas 13 ze 180). Potwierdzone: 184/184 nagranych zapytań.
   Typy `type`: `game`, `mod`, `dlc`, `spam` (pakiety/edycje zbiorcze, `visible_in_library: false`).
3. Licznik „Posiadane gry” = wydania `owned` z `type ∈ {game, mod}` i `visible_in_library` – **włącznie z ukrytymi przez użytkownika**
   (u nas 102 game + 1 mod = 103, w tym 1 ukryta). Siatka biblioteki nie pokazuje ukrytych. Zweryfikowane `og biblioteka` = 103.
   `galaxyInitData.initialGameReleaseKeys.ownedGameReleaseKeys` zawiera wszystkie 180 kluczy (filtr robi front na podstawie game pieces).
4. Obrazy: `url_format` z `{formatter}` i `{ext}` (np. `_glx_vertical_cover`, `_glx_square_icon_v2`, `_glx_bg_top_padding_7`; `.webp`).
- Zewnętrzne platformy: `GET https://external-accounts.gog.com/users/{uid}/platform_login_sessions`, `GET https://external-users.gog.com/users/{uid}/external_users`, gamesdb `platforms/steam/...`.

## 3. Granie i statystyki
- `GET https://gameplay.gog.com/users/{uid}/touches` → `{limit, page_token, items[{release_per_platform_id, date_touched}]}` (ostatnio dotykane gry, stronicowanie tokenem).
- **Czas gry (wszystkie platformy, także GOG)**: `GET https://gameplay.gog.com/users/{uid}/external_game_time_stats?_version=2` →
  `{limit: 200, page_token, next_page_token?, items[{release_per_platform_id, last_played_date (unix), game_time{time_sum (minuty)}}]}`.
  Stronicowanie `&page_token=<next_page_token>` (Galaxy wykrywa pętle tokenów). Zweryfikowane: `og` = tabela `GameTimes` Galaxy dla 180/180 wydań.
- Inne ścieżki gameplay z binarki: `external_releases/{}/users/{}/sessions`, `…/sessions_sum`, `games/{}/users/{}/sessions`,
  `users/{}/external_game_time_sums(_per_platform)`, `users/{}/external_achievements(_stats)`, `external_releases/{}/users/{}/achievements`,
  `releases/{}/users/{}/touches`, `users/{}/friends_recently_played`, `users/{}/games/{}/friends_recent_activity|friends_owning_game`.
- Zapisy w chmurze: `GET https://cloudstorage.gog.com/v2/users/{uid}/containers?limit=50&page=1` →
  `{pagination{page, limit, pages}, items[{games[], container{size, files, space_id, quota}}]}`.

## 4. Społeczność
- `GET https://chat.gog.com/users/{uid}/friends_main` → `items[{user_id, username, is_employee, friend_status, images{medium, medium_2x}, room{id, participants[], second_participant, name, last_active, unread_messages_count, state, …}}]`.
- `GET https://chat.gog.com/users/{uid}/invitations`.
- Obecność: `POST https://presence.gog.com/users/{uid}/status` `{"application_type":"GOG Galaxy","force_update":false,"presence":"online","version":"2.1.13.83"}` → 204;
  `GET https://presence.gog.com/statuses?user_id=…`.
- Powiadomienia: `GET https://notifications.gog.com/clients/46899977096215655/users/{uid}/notifications?types=…`; na żywo `wss://notifications-pusher.gog.com` (protobuf).

## 5. Sklep i reszta
`catalog.gog.com/v1/catalog`, `pricing.gog.com/v1/products/{personalized_prices,lowest_price_before_discount}?countryCode&currencyCode&productIds`,
`api.gog.com/v2/games/{id}`, `recommendations-api.gog.com/v1/recommendations/{galaxy_generic,new_arrivals,tags/}`, `galaxy-promos.gog.com/active/banners`,
`patrons.gog.com/v1/patrons`, `embed.gog.com/{cart,user/wishlist-available-only.json,api/news}`, konfiguracja: `cfg.gog.com/desktop-galaxy-client/config.json`,
`remote-config.gog.com/components/{galaxy_client,galaxy_plugins,GOGGalaxyCommunicationService/clients/{id}}`.

## Telemetria (w labie ZABLOKOWANA, w OpenGalaxy nie implementujemy)
`insights-collector.gog.com/clients/{id}/events` (np. `client_launched`, `account_type: admin`), `galaxy-client-reports.gog.com/problem.php`
(raporty błędów, m.in. `isRunningOnWine`), `galaxy-logs-collector.gog.com` (CrashReporter), `galaxy-log.gog.com` (GalaxyCommunication).
Blokada: hak `getaddrinfo`/`gethostbyname` w `lab/frida/gadget_tls.js` (tylko procesy GOG).

## Lokalny stan GOG Galaxy (`ProgramData/GOG.com/Galaxy/storage`)
- `galaxy-2.0.db` (86 tabel): m.in. LibraryReleases, LicensedReleases, ReleaseKeys, GamePieces (+GamePieceTypes: 29 typów), GameTimes(userId, releaseKey, minutesInGame),
  LastPlayedDates, Achievements/UserAchievements/LocalizedAchievements, Builds, Products, Manifests, CloudSaves*, ProductAuthorizations, WebCache*.
- `etags.db`: tabela ETags(requestUrlHash = **MD5 pełnego URL**, eTag, response = treść skompresowana zlib/gzip, requestedAt) – lokalny bufor odpowiedzi
  (pozwala odczytać odpowiedzi, które w nagraniu przyszły jako 304).
- `jobs.db`: kolejka zadań (pobieranie/instalacja) – do zbadania w R5.

## 6. Pobieranie i instalacja – content-system v2 (nagrane: instalacja Eye of the Beholder, 2026-12-09)
Kolejność (GalaxyClient przez GnuTLS; wszystkie z X-Instance/X-Visit, część z Authorization):
1. **Ekran instalacji**: natywny → front `OpenInstallationScreen {GameReleaseKey}`, potem `FetchInstallationData` z `languages[{code, compressedSize, size}]`,
   `eulas{gogUrl: https://gog-cdn-fastly.gog.com/content-system/v2/eulas/eula_pl-PL, …}`, `ownership{productId: true}`; front pobiera EULA przez `http.get`.
   Galaxy sprawdza też (HEAD, 404 = brak) EULA niestandardowe: `content-system/v2/eulas/custom_eula/{id}/windows/eula_<lang>`, `…/eulas/{id}/windows/…`, `…/eulas/dependencies/<Dep>/eula_<lang>.html`.
2. **Buildy**: `GET https://content-system.gog.com/products/{productId}/os/windows/builds?_version=2&generation=2` (Bearer) →
   `{total_count, count, has_private_branches, items[{build_id, product_id, os, branch, version_name, tags[], public, date_published, generation, urls[2 CDN], link?}]}`.
3. **Manifest repozytorium (buildu)**: `GET https://<cdn>/content-system/v2/meta/{aa}/{bb}/{hash}` (aa/bb = pierwsze 2+2 znaki hasha) → **zlib(JSON)**:
   `{baseProductId, buildId, clientId, clientSecret, dependencies["DOSBox074_2CS"], depots[{productId, languages[], manifest, size, compressedSize}],
   offlineDepot{…languages["*"]}, installDirectory, platform, products[{productId, name, temp_executable, temp_arguments}], scriptInterpreter, tags[], version}`.
   CDN-y: `gog-cdn.gcdn.co`, `gog-cdn-fastly.gog.com` (manifesty bez tokenu).
4. **Manifest depotu**: ten sam wzór `meta/{aa}/{bb}/{manifest}` → zlib(JSON) `{version, depot{items[{type: DepotFile, path, flags["executable"]?, chunks[{md5, size, compressedMd5, compressedSize}]}]}}`.
5. **Podpisany link**: `GET https://content-system.gog.com/products/{productId}/secure_link?_version=2&generation=2&path=/` (Bearer) → adres CDN z tokenem
   `https://gog-cdn-fastly.gog.com/token=nva=<wygaśnięcie>~dirs=4~token=<…>/content-system/v2/store/{productId}`.
6. **Fragmenty**: `GET <secure_link>/{aa}/{bb}/{compressedMd5}` z `Range: bytes=0-` → 206, treść = zlib(fragment); weryfikacja md5 przed i po rozpakowaniu.
7. **Zależności** (redist, np. DOSBox): `GET https://content-system.gog.com/dependencies/repository?_version=2&generation=2` →
   `{build_id, generation, repository_manifest_urls[{endpoint_name, url, url_format, priority, max_fails, supports_generation, fallback_only}], urls[…]}`;
   manifesty `…/content-system/v2/dependencies/meta/{aa}/{bb}/{hash}`, fragmenty `…/content-system/v2/dependencies/store/{aa}/{bb}/{md5}` (bez tokenu).
8. Stan zadania: natywny → front `JobQueueStateChanged {IsBandwidthLimitActive, Jobs[{JobId, GameReleaseKey, Type: ProductInstall, State: Scheduled|Running|…,
   Phase: None|GettingFileList|DownloadingFiles|…, DownloadSize, RemainingDownloadSize, PatchSize, VerificationSize, Progress{OverallProgressValue, PhaseProgressValue}, Name{slug, parameters}}]}`.
9. **Na dysku**: `<libraryPath>/<installDirectory>/` + `goggame-{id}.info` (`{buildId, clientId, gameId, language, languages, name,
   playTasks[{type: FileTask|URLTask, category: game|tool|document, isPrimary, path, arguments, workingDir, link}]}`) + `goggame-{id}.hashdb`,
   `__redist`, `__support`, `cloud_saves`. Dla gier DOS: `DOSBOX\dosbox.exe -conf "..\dosbox_*.conf" … -noconsole -c "exit"` → na Linuksie systemowy DOSBox z tymi samymi plikami .conf.
10. **Reguły rozmieszczenia (sprawdzone na EoB)**: depoty produktu bazowego z `languages` ∋ `*` lub wybrany język; przy kolizji ścieżek wygrywa późniejszy depot.
    Pliki z flagą `support`: `app\x` → katalog gry, `save\x` → katalog gry tylko gdy plik jeszcze nie istnieje. Zależności z `dependencies[]` produktu,
    które w repozytorium mają `internal: true` (np. DOSBox074_2CS), idą do katalogu gry; pozostałe (DirectX, VC++) to redisty Windows – pomijane.
    Wynik `og zainstaluj … --system windows`: 42/42 wspólne pliki identyczne (MD5) z instalacją Galaxy; różnice to tylko artefakty Galaxy/Inno
    (`unins000.*`, `*.ico`, `goglog.ini`, `goggame-galaxyfilelist.ini`, skrót `.lnk`).

## 7. Wybór systemu i instalatory offline (Linux)
- Content-system zna tylko `windows` i `osx` (`/products/{id}/os/linux/builds` → 404 dla wszystkich sprawdzonych gier).
- Wersje linuksowe: `GET api.gog.com/products/{id}?expand=downloads` → `downloads.installers[{os: windows|mac|linux, language, version, files[{downlink, size}]}]`;
  `downlink` (Bearer) → JSON `{downlink, checksum}`; `checksum` → XML z `md5` całego pliku.
- Instalator `.sh` = skrypt MojoSetup + doklejony ZIP. Nie uruchamiamy skryptu: czytamy ZIP, rozpakowujemy `data/noarch/*` do `<biblioteka>/<tytuł>`,
  zachowując tryby uniksowe i dowiązania. Wynik: `start.sh`, `gameinfo` (tytuł/wersja), gra i własny DOSBox/biblioteki w podkatalogach.
- OpenGalaxy: `og systemy <gra>` pokazuje dostępne systemy; `og zainstaluj <gra> --system linux|windows|osx`; domyślnie linux > windows > osx.
  Znacznik `.opengalaxy.json` w katalogu gry: `{product_id, tytul, system, metoda, wersja, build_id, jezyk, pliki, bajty}`.

## 8. Granie – uruchomienie, czas gry, obecność, chmura (nagrane: dwie sesje Eye of the Beholder w GOG Galaxy, 2026-12-10)
- **Uruchomienie**: Galaxy startuje główne zadanie `playTasks[isPrimary]` z `goggame-{id}.info` (`path`, `arguments`, `workingDir` względem katalogu gry).
  Zadania `category: tool` (np. „Graphic Mode Setup”) i `document` (PDF, URL) są dodatkowymi pozycjami menu.
- **Obecność** (GalaxyClient, przy starcie i końcu gry): `POST presence.gog.com/users/{uid}/status`
  start `{"application_type":"GOG Galaxy","force_update":false,"game_id":"<product_id>","version":"2.1.13.83"}` → 204,
  koniec ten sam bez `game_id`, `force_update: true`.
- **Czas gry** (GalaxyClient, po zamknięciu gry): `POST gameplay.gog.com/games/{product_id}/users/{uid}/sessions`
  `{"session_date": <unix, koniec sesji>, "time": <pełne minuty>}` → 201. To przyrost: `sessions_sum.time_sum` 2 → 4 (sesja OpenGalaxy) → 5.
  Minuty obcinane w dół (127 s → 2, ~108 s → 1). `session_date` staje się `last_played_date`.
  Odczyt: `GET gameplay.gog.com/external_releases/gog_{id}/users/{uid}/sessions_sum` → `{last_played_date, time_sum}` (bywa chwilowo nieaktualne).
- **Po sesji** Galaxy odświeża: `…/achievements`, `/touches`, `…/friends_recent_activity`, `sessions_sum`, `achievements_stats`.
- **Zapisy w chmurze** (GalaxyCommunication, przed startem i po końcu gry):
  token gry `GET auth.gog.com/token?client_id=<clientId gry>&client_secret=<clientSecret gry>&grant_type=refresh_token&refresh_token=<…>&without_new_session=1`
  (para gry z manifestu repozytorium builda), potem `GET cloudstorage.gog.com/v1/{uid}/{clientId}?limit=10000` (nagłówek `X-Session`)
  → lista obiektów; nagłówki `X-Container-Meta-Quota-Bytes: 209715200`, `X-Container-Object-Count`. EoB nie ma zapisów w chmurze (`[]`).
  Lokalizacje zapisów: `remote-config.gog.com/components/galaxy_client/clients/{clientId}?component_version=2.1.13` (do rozpracowania).
- **OpenGalaxy**: czas gry zgłaszany domyślnie (wyłączenie `og prywatnosc --czas-gry nie`), obecność domyślnie wyłączona
  (`og prywatnosc --obecnosc tak`), niewysłane sesje czekają w `~/.local/share/opengalaxy/sesje.jsonl`. Telemetrii brak.

### 8.1 Zapisy w chmurze – szczegóły (nagrane: wysłanie i pobranie pliku testowego EoB, 2026-12-10)
- **Lokalizacje**: `GET remote-config.gog.com/components/galaxy_client/clients/{clientId}?component_version=2.1.13` (Bearer użytkownika)
  → `content.{Windows|MacOS}.cloudStorage{enabled, locations[{name: "saves", location: "<?INSTALL?>/cloud_saves"}]}`, `content.cloudStorage.quota`.
  Znaczniki: `INSTALL`, `SAVED_GAMES`, `DOCUMENTS`, `APPLICATION_DATA_LOCAL`, `APPLICATION_DATA_LOCAL_LOW`, `APPLICATION_DATA_ROAMING`.
  Galaxy tworzy katalog lokalizacji przy instalacji; gry DOS montują go jako nakładkę (`mount C "..\cloud_saves" -t overlay`).
- **Token gry**: `clientId`/`clientSecret` z manifestu repozytorium builda; odświeżenie tokenem użytkownika nie unieważnia jego refresh_token.
- **Lista**: `[{bytes, last_modified (czas wysłania), hash (= Etag), name: "saves/OGTEST.SAV", content_type}]`; nagłówki kontenera
  `X-Container-Meta-Locallastmodified-{nazwa}` i `…-{hex(nazwa)}`, `X-Container-Bytes-Used`, `X-Container-Object-Count`.
- **Wysłanie**: `PUT /v1/{uid}/{clientId}/{nazwa}/{ścieżka}` (chunked, `Expect: 100-continue`), `Content-Encoding: gzip`, treść = gzip
  (nagłówek `1f8b 0800 00000000 00 0b`, deflate jak zlib), `Etag` = MD5 skompresowanej treści, `X-Object-Meta-LocalLastModified` (ISO 8601, UTC)
  → 201; potem `POST /v1/{uid}/{clientId}` z `X-Container-Meta-LocalLastModified-saves` i `…-7361766573` (data HTTP) → 204.
- **Pobranie**: `GET …/{nazwa}` → gzip; Galaxy ustawia czas modyfikacji pliku z `X-Object-Meta-LocalLastModified`.
  Galaxy synchronizuje przed startem gry i po jej zamknięciu (GalaxyCommunication), pobierając pliki, gdy chmura jest nowsza.
- **Weryfikacja OpenGalaxy**: plik wysłany przez Galaxy pobrany przez `og chmura` (treść i czas), dwa pliki wysłane przez `og chmura`
  pobrane przez GOG Galaxy (treść i czas); Etag zgodny bajt w bajt (flate2 z zlib-rs). Pliki testowe usunięte z chmury.

## 9. SDK gier ↔ usługa komunikacyjna (TCP 127.0.0.1:9977) (nagrane: Prison Architect ↔ GOG Galaxy, 2026-12-10)
- **Ściana**: GalaxyCommunication.exe zbudowany z protobuf-lite – bez deskryptorów, tylko tablice nazw enumów. Źródło zewnętrzne:
  `proto/gog_protocols` (Yepoleb, CC0). Nazwy typów zgodne z tablicami w GalaxyCommunication.exe 2.1.1.90, układ pól zgodny z nagraniem
  (`lab/frida/sdk_9977.js` – podsłuch libc sendmsg/recvmsg w procesie Wine, `analysis/tools/sdk_dekoder.py`).
- **Ramka**: `u16 BE` rozmiar nagłówka, `gog.protocols.pb.Header{sort, type, size, oseq; rozszerzenia rseq=100, code=101, description=102}`, treść.
  Sort 1 = communication_service, 2 = webbroker (tematy), 3/6/7 = nakładka. Odpowiedź: ten sam sort, `type+1`, `rseq = oseq` żądania.
- **Przebieg w Galaxy**: LIBRARY_INFO (odp. `C:\ProgramData\GOG.com\Galaxy\redists\peer\msvc-18`, UPDATE_COMPLETE) → AUTH_INFO
  (gra podaje client_id/client_secret/pid; usługa wymienia refresh_token użytkownika na token gry i oddaje nowy refresh_token, user_id
  = id konta z bajtem typu 0x02 na górze, nazwę użytkownika) → SUBSCRIBE_TOPIC friends/presence/chat (sort 2) → GET_USER_STATS → GET_USER_ACHIEVEMENTS.
  REST w tle: `GET gameplay.gog.com/clients/{client_id}/users/{uid}/achievements` i `/stats` z tokenem gry.
- **Usługa Windows**: Galaxy.dll najpierw uruchamia usługę `GalaxyCommunication` przez menedżer usług; bez niej
  „GalaxyRuntimeError - Could not start GalaxyService”. OpenGalaxy rejestruje w prefiksie gry atrapę (`tools/galaxy-service`), która tylko
  zgłasza RUNNING; protokół obsługuje `og` po stronie Linuksa (loopback wspólny z Wine/Protonem).
- **GalaxyPeer**: `cfg.gog.com/desktop-galaxy-peer/8/master/files-windows.json` → `{baseURI}/{resource}` (ZIP), do `redists\peer\msvc-*`.
- **Odblokowanie** (z kodu comet, jeszcze nie nagrane na żywo): `POST …/achievements/{id}` `{"date_unlocked": ISO}`; czyszczenie: `date_unlocked: null`;
  statystyka: `POST …/stats/{id}` `{"value": n}`; kasowanie wszystkich: `DELETE …/achievements`, `DELETE …/stats`.
- **Weryfikacja OpenGalaxy**: Prison Architect pod GE-Protonem z `og graj` – ta sama sekwencja wiadomości co z GOG Galaxy,
  GET_USER_ACHIEVEMENTS_RESPONSE 4943 B jak w nagraniu Galaxy; gra nie zgłasza już błędu GalaxyService.

## 10. Aktualizacja, sprawdzanie plików, odinstalowanie (OpenGalaxy)
- Każda instalacja zapisuje `.opengalaxy-pliki.json`: ścieżka, rozmiar i (content-system) md5+rozmiar kolejnych fragmentów
  albo (instalator linuksowy) md5 całego pliku.
- **Aktualizacja** (`og aktualizacje`, `og aktualizuj`): content-system – najnowszy publiczny build gen. 2 kontra `build_id` w znaczniku;
  pobierane są tylko pliki o innej liście fragmentów, pliki nieobecne w nowym buildzie są usuwane. Wersja linuksowa – nowa wersja
  instalatora → rozpakowanie całości i usunięcie zbędnych plików.
  Sprawdzone: Prison Architect The_Jailhouse101 → 102: 8 z 25 plików (390,8 MB), wynik identyczny (MD5) z czystą instalacją 102.
  **Łatki binarne (R5, z plików GalaxyClient.exe i sprawdzone na żywo, 2026-12-11):**
  1. `GET https://content-system.gog.com/products/{id}/patches?_version=4&from_build_id={stary}&to_build_id={nowy}` →
     `{id, from_build_id, to_build_id, link}`; brak łatki → 404 `"Patch for given builds not found"` (bez `_version=4` zawsze 404).
  2. `link` → manifest łatki (zlib JSON): `{baseProductId, clientId, clientSecret, algorithm: "xdelta3", buildId_source, buildId_target,
     products[], depots[{productId, manifest, size, compressedSize, languages, osBitness}]}`.
  3. Manifest depotu łatki: `…/content-system/v2/patches/meta/{aa}/{bb}/{hash}` (zlib) → `depot.items[{type: "DepotDiff", md5_source,
     md5_target, path_source, path_target, md5, chunks[{md5, size, compressedMd5, compressedSize}]}]`.
  4. Fragmenty: `secure_link?_version=2&generation=2&path=/&root=/patches/store` → `…/content-system/v2/patches/store/{productId}/{aa}/{bb}/{compressedMd5}`
     (zlib, jak fragmenty gry). Złączone fragmenty = różnica VCDIFF (RFC 3284) xdelta3: nagłówek `d6 c3 c4 00`, `VCD_APPHEADER`,
     okna `VCD_SOURCE` z sumą Adler-32, bez kompresji wtórnej.
  5. Galaxy (komunikaty w GalaxyClient.exe): łatka tylko gdy zainstalowany plik ma `md5_source` („mismatched hash … Discarding patch”),
     wynik sprawdzany z `md5_target`; pliki bez łatki pobierane normalnie.
  OpenGalaxy (`og aktualizuj`, aktualizacje w interfejsie) robi to samo, z własnym dekoderem VCDIFF w Ruście (`og-core/src/vcdiff.rs`);
  gdy łatka się nie uda, pobiera cały plik. Prison Architect 101 → 102: 8 zmienionych plików, 5 z łatek, do pobrania 66,2 MB zamiast
  390,8 MB; wszystkie 25 plików identyczne (MD5) z czystą instalacją 102.
- **Sprawdzanie plików** (`og sprawdz`): md5 każdego fragmentu (content-system) albo całego pliku (linux); uszkodzone lub brakujące pliki
  są pobierane ponownie (linux: rozpakowywane z zachowanego instalatora). Pliki `save\…` z flagą `support` nie są nadpisywane.
- **Odinstalowanie** (`og odinstaluj [--wszystko]`): usuwa pliki z listy i puste katalogi; pliki utworzone przez grę zostają i są wypisywane.
- `og zainstaluj --build <id>` instaluje wskazany (np. starszy) build; `og systemy --buildy` pokazuje listę.

## 11. Powiadomienia na żywo i społeczność (OpenGalaxy, 2026-12-10)
- **Pusher** `wss://notifications-pusher.gog.com/` (nagłówek Origin `https://embed.gog.com`): ramki webbroker (sort 2) jak w SDK, jedna na
  wiadomość binarną WebSocket. AUTH_REQUEST `{1:"Bearer <access_token>"}` → AUTH_RESPONSE kod 200; SUBSCRIBE_TOPIC_REQUEST `{1: temat}` →
  SUBSCRIBE_TOPIC_RESPONSE; zdarzenia MESSAGE_FROM_TOPIC `{1: temat, 2: JSON, 3: id}`.
  Tematy (frontend Galaxy, `PusherTopic`): friends(:removed/:consumed), presence, own_presence, chat(:removed/:consumed),
  user_notification(…), activity_feed(…), external_accounts, external_users, announcement(…), dreamlist(…), gameplay.
  Sprawdzone: zmiana własnej obecności → `[presence] {"key":"new_own_presence_status","data":{"presence":"invisible","user_id":…,"client_id":…}}`;
  GalaxyCommunication przekazuje grom `gameplay` `{"key":"userScoresChanged","data":{"scores":[{api_key, period, score}]}}`.
- **Obecność**: `POST presence.gog.com/users/{uid}/status` przyjmuje `presence` online|invisible (away → 400);
  `GET presence.gog.com/statuses?user_id=…` → `items[{user_id, presence, game_id?, client_id?, data{status, metadata, connect}}]`, offline pomijani.
- **Znajomi**: `chat.gog.com/users/{uid}/friends_main`; **zaproszenia**: `chat.gog.com/users/{uid}/invitations`;
  **powiadomienia**: `notifications.gog.com/clients/46899977096215655/users/{uid}/notifications?types=chat,friends,announcement,dreamlist,user_notification` (types wymagane).
- OpenGalaxy: `og znajomi`, `og powiadomienia`, `og nasluchuj [--surowe]` (ponowne łączenie co 10 s).

## Tabele wyników (leaderboards, 2026-12-11)
Z GalaxyCommunication.exe (GameplayHttpClient: `clients`, `users`, `leaderboards`, `entries`, `keys`, `range_start`, `range_end`,
`user`, `count_before`, `count_after`, `force`) i sprawdzone na żywo tokenem gry (Alien: Isolation – 48 tablic):
- `GET gameplay.gog.com/clients/{client_id}/leaderboards[?keys=a,b]` → `{items[{id (tekst), key, name, sort_method: asc|desc,
  display_type: numeric|seconds|milliseconds, client_id, locale, is_localized, trusted}], limit, total_count}`.
- `GET …/clients/{client_id}/leaderboards/{id}/entries?range_start=0&range_end=9` (albo `user={uid}&count_before&count_after`,
  albo `users=a,b`) → `{items[{rank, score, user_id (tekst), details (base64 bez dopełnienia)}], leaderboard_entry_total_count}`.
- `POST …/clients/{client_id}/users/{uid}/leaderboards/{id}` `{score, force, details}` → `{old_rank, new_rank, leaderboard_entry_total_count}`;
  brak poprawy → konflikt („no improvement in score”). `POST …/clients/{client_id}/leaderboards` `{key, name, sort_method, display_type}` → `{id}`.
- SDK (communication_service, typy 31–42): GET_LEADERBOARDS(_BY_KEY), GET_LEADERBOARD_ENTRIES_GLOBAL/AROUND_USER/FOR_USERS,
  SET_LEADERBOARD_SCORE, CREATE_LEADERBOARD – obsługiwane przez usługę OpenGalaxy (`og-core/src/sdk.rs`, `wyniki.rs`);
  id użytkownika w SDK = id konta z bajtem typu 0x02. Token gry dostaje się tylko na posiadany produkt bazowy (inaczej 403
  „does not have the license”). Zapis wyniku z gry jeszcze nie sprawdzony na żywo.

## Bezpieczeństwo usługi SDK (2026-12-14)
Port 9977 nasłuchuje na 127.0.0.1, ale łączyć może się każdy lokalny program, a AUTH_INFO wydaje token gry i refresh token
konta. Od tej wersji usługa: (1) przyjmuje tylko połączenia od programów tego samego użytkownika – właściciel gniazda klienta
z `/proc/net/tcp` (w razie wątpliwości odmowa); (2) wydaje token tylko dla `client_id` gry uruchomionej przez `og graj`
(z buildu gry i z jej `goggame-*.info`); inny `client_id` → odpowiedź z kodem 403. Usługa działa tylko w czasie gry.
Pomysł zabezpieczenia jak w irori (`crates/gog-galaxy/src/peer.rs`), implementacja własna.

## Weryfikacja i naprawa w GOG Galaxy (nagranie 2026-12-14, Eye of the Beholder)
- Front → natywny: `{"Command":"Verify","Arguments":{"GameReleaseKey":"gog_<id>"}}` (`VerifyRepairService.verifyInstallation`).
- To zwykłe zadanie aktualizacji do tego samego buildu: `UpdateProductTask … [verify/repair]`, w kolejce `Type: ProductUpdate`;
  stan produktu `operation state: repairing` (w trakcie przenoszenia `installation state: updatingUnplayable`).
- Fazy `JobQueueStateChanged`: `None` → `InstallStarted` → `ScanningInstalledFiles` → `GettingFileList` → `DownloadingFiles`
  → `MovingFiles` → `ExecutingSetup` → `Finalizing`.
- Przebieg (log GalaxyClient): manifesty depotów bieżącego buildu („Found N file(s) … depot …”), potem
  „Scanning (with rehashing) installation directory” – liczenie sum wszystkich zainstalowanych plików; do pobrania tylko
  brakujące/niezgodne pliki (tu 1 plik: zależność `ISI` – `__redist\ISI\scriptinterpreter.exe`, 1,25 MB) do `!Temp`,
  przeniesienie, globalne zależności przez usługę (`MoveAndVerifyGlobalDependencyRequest`), uruchomienie instalatorów
  zależności i „support”, zapis `goggame-galaxyFileList.ini` i listy plików (43) w bazie.
- OpenGalaxy (`og sprawdz`) robi to samo dla plików gry (MD5 każdego fragmentu, pobranie tylko złych/brakujących, pliki
  `save\…` z flagą support nienadpisywane); redisty Windows (ISI, DirectX, VC++) świadomie pomija, a `goggame-galaxyFileList.ini`
  nie jest potrzebny.

