# Katalog API natywnego klienta GOG Galaxy 2.1.13.83

Źródło: jawny tekst TLS (Frida na GnuTLS, `lab/frida/gadget_tls.js` + `watcher.cjs`) od startu procesów. Tokeny ukryte.
Schematy (autoryzacja, parametry, stronicowanie, pola odpowiedzi) wszystkich 92 punktów: [SCHEMATY_API.md](SCHEMATY_API.md).
Generowane: `analysis/api/` z `lab/mcp/siec/frida-tls-*.jsonl`. `{id}` = liczba (user/product id).

| Metoda | Host | Ścieżka | Ile | Proces | Parametry | Status | Typ |
|---|---|---|---|---|---|---|---|
| GET | `api.gog.com` | `/v2/games/{id}` | 5 | GalaxyClient.exe |  | 304×5 |  |
| GET | `auth.gog.com` | `/token` | 2 | GalaxyClient.exe, GalaxyCommunication.exe | _gog_request_id=…&client_id=…&client_secret=…&grant_type=…&refresh_token=…<br>client_id=…&client_secret=…&grant_type=…&refresh_token=… | 200×2 | application/json |
| GET | `catalog.gog.com` | `/v1/catalog` | 2 | GalaxyClient.exe | countryCode=…&currencyCode=…&hideOwned=…&limit=…&onlyDlcForOwned=…&order=…&page=…&productType=…<br>countryCode=…&currencyCode=…&hideOwned=…&limit=…&order=…&page=…&tags=… | 200×2 | application/json |
| GET | `cfg.gog.com` | `/desktop-galaxy-client/config.json` | 2 | GalaxyClient.exe |  | 304×2 |  |
| GET | `chat.gog.com` | `/users/{id}/friends_main` | 1 | GalaxyClient.exe |  | 200×1 | application/json |
| GET | `chat.gog.com` | `/users/{id}/invitations` | 2 | GalaxyClient.exe |  | 200×2 | application/json |
| GET | `cloudstorage.gog.com` | `/v2/users/{id}/containers` | 1 | GalaxyClient.exe | limit=…&page=… | 200×1 | application/json |
| GET | `embed.gog.com` | `/api/news` | 1 | GalaxyClient.exe | language_code=…&limit=… | 200×1 | application/json |
| GET | `embed.gog.com` | `/cart` | 2 | GalaxyClient.exe | galaxy_cart_counter | 200×2 | application/json |
| GET | `embed.gog.com` | `/user/wishlist-available-only.json` | 2 | GalaxyClient.exe |  | 200×2 | application/json |
| GET | `embed.gog.com` | `/userData.json` | 1 | GalaxyClient.exe |  | 200×1 | application/json |
| GET | `external-accounts.gog.com` | `/users/{id}/platform_login_sessions` | 2 | GalaxyClient.exe |  | 200×2 | application/json |
| GET | `external-users.gog.com` | `/users/{id}/external_users` | 2 | GalaxyClient.exe |  | 200×2 | application/json |
| POST | `galaxy-client-reports.gog.com` | `/problem.php` | 1 | GalaxyClient.exe |  | 200×1 | text/html |
| GET | `galaxy-library.gog.com` | `/users/{id}/releases` | 1 | GalaxyClient.exe |  | 200×1 | application/json |
| GET | `galaxy-promos.gog.com` | `/active/banners` | 1 | GalaxyClient.exe |  | 304×1 |  |
| GET | `gameplay.gog.com` | `/users/{id}/external_game_time_stats` | 1 | GalaxyClient.exe | _version=… | 304×1 | application/json |
| GET | `gameplay.gog.com` | `/users/{id}/touches` | 1 | GalaxyClient.exe |  | 200×1 | application/json |
| GET | `gamesdb.gog.com` | `/platforms/gog/external_releases/4` | 1 | GalaxyClient.exe |  | 304×1 |  |
| GET | `gamesdb.gog.com` | `/platforms/gog/external_releases/5` | 1 | GalaxyClient.exe |  | 304×1 |  |
| GET | `gamesdb.gog.com` | `/platforms/gog/external_releases/{id}` | 176 | GalaxyClient.exe | sso_success=… | 304×161 200×13 302×2 | application/json |
| GET | `gamesdb.gog.com` | `/platforms/steam/external_releases/{id}` | 4 | GalaxyClient.exe |  | 304×4 |  |
| POST | `insights-collector.gog.com` | `/clients/{id}/events` | 8 | GalaxyClient.exe |  | 200×8 |  |
| GET | `notifications.gog.com` | `/clients/{id}/users/{id}/notifications` | 3 | GalaxyClient.exe | types=… | 200×3 | application/json |
| GET | `patrons.gog.com` | `/v1/patrons` | 1 | GalaxyClient.exe | galaxyUserIds=… | 200×1 | application/json |
| GET | `presence.gog.com` | `/statuses` | 1 | GalaxyClient.exe | user_id=… | 200×1 | application/json |
| GET | `presence.gog.com` | `/users/{id}/status` | 1 | GalaxyClient.exe |  | 404×1 | text/html |
| POST | `presence.gog.com` | `/users/{id}/status` | 1 | GalaxyClient.exe |  | 204×1 |  |
| GET | `pricing.gog.com` | `/v1/products/lowest_price_before_discount` | 29 | GalaxyClient.exe | countryCode=…&currencyCode=…&productIds=… | 200×29 | application/json |
| GET | `pricing.gog.com` | `/v1/products/personalized_prices` | 29 | GalaxyClient.exe | countryCode=…&currencyCode=…&productIds=… | 200×29 | application/json |
| GET | `recommendations-api.gog.com` | `/v1/recommendations/galaxy_generic` | 1 | GalaxyClient.exe | country_code=…&currency=…&limit=…&user_id=… | 200×1 | application/json |
| GET | `recommendations-api.gog.com` | `/v1/recommendations/new_arrivals` | 1 | GalaxyClient.exe | country_code=…&currency=…&limit=…&user_id=… | 200×1 | application/json |
| GET | `recommendations-api.gog.com` | `/v1/recommendations/tags/` | 1 | GalaxyClient.exe | country_code=…&currency=…&limit=…&mandatory_tags=…&n_tags=…&user_id=… | 200×1 | application/json |
| GET | `remote-config.gog.com` | `/components/GOGGalaxyCommunicationService/clients/{id}` | 1 | GalaxyCommunication.exe | _gog_request_id=…&component_version=…&context_region=… | 200×1 | application/json |
| GET | `remote-config.gog.com` | `/components/galaxy_client` | 2 | GalaxyClient.exe | component_version=… | 200×2 | application/json |
| GET | `remote-config.gog.com` | `/components/galaxy_plugins` | 1 | GalaxyClient.exe | component_version=… | 200×1 | application/json |
| GET | `sso.gog.com` | `/session/relogin` | 2 | GalaxyClient.exe | redirect_url=… | 302×2 | text/html |
| GET | `users.gog.com` | `/users/{id}` | 1 | GalaxyClient.exe |  | 200×1 | application/json |
| GET | `www.gog.com` | `/api/news` | 1 | GalaxyClient.exe | language_code=…&limit=… | 302×1 |  |

## Przykładowe treści (skrócone)

### POST insights-collector.gog.com/clients/{id}/events
Żądanie: `{"data":{"account_type":"admin","launch_type":"manual"},"date":"2026-12-09T21:35:52Z","type":"client_launched","uuid":"4959f2b6-4b23-4b9e-bb26-d4c1baa0453d"}`

### POST galaxy-client-reports.gog.com/problem.php
Żądanie: `problem_message={"Arguments":{"applicationType":"GOG Galaxy","clientVersion":"2.1.13.83","detectedOsVersion":"win10","detectedWineVersion":"10.0","error":"Failed to write Vulkan registry keys.","isRunningOnWine":true,"os":"windows","osIdentification":"windows: Windows 10 10.0 (Build 19043)","updateC`

### POST presence.gog.com/users/{id}/status
Żądanie: `{"application_type":"GOG Galaxy","force_update":false,"presence":"online","version":"2.1.13.83"}`

