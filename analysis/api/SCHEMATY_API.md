# Schematy API GOG (z nagrań GOG Galaxy 2.1.13.83)

Generowane przez `analysis/tools/api_schematy.py` z próbek `frida_http.py` (jawny tekst TLS z Fridy).
Tylko nazwy pól i typy – bez wartości. `{id}` = liczba, `{hash}` = 32 znaki hex.

Punktów: 92. Autoryzacja: *token użytkownika* = Bearer z logowania klienta Galaxy (client_id 46899977096215655), *token gry* = Bearer z wymiany refresh tokenu na client_id gry (usługa SDK). Stronicowanie = pola/parametry rozpoznane jako stronicujące.

### GET `api.gog.com/products/{id}`

- nagrań: 5 (GalaxyClient.exe); kody: 200×5
- autoryzacja: Bearer – token użytkownika
- parametry: `expand`, `locale`
- odpowiedź: `{id: liczba, title: tekst, purchase_link: tekst, slug: tekst, content_system_compatibility: {windows: bool, osx: bool, linux: bool}, languages: {en: tekst}, links: {purchase_link: tekst, product_card: tekst, support: tekst, forum: tekst}, in_development: {active: bool, until: null}, is_secret: bool, is_installable: bool, game_type: tekst, is_pre_order: bool, release_date: null, images: {background: tekst, logo: tekst, logo2x: tekst, sidebarIcon: tekst, sidebarIcon2x: tekst, menuNotificationAv: tekst, menuNotificationAv2: tekst, icon: tekst}, dlcs: [], downloads: {installers: [{id, name, os, language, language_full, version, total_size, files}], patches: [], language_packs: [], bonus_content: [{id, name, type, count, total_size, files}]}…}`

### GET `api.gog.com/v2/games/{id}`

- nagrań: 48 (GalaxyClient.exe); kody: 200×38, 304×10
- autoryzacja: Bearer – token użytkownika, brak
- parametry: `locale`, `nonComplete`
- stronicowanie: `_links`
- odpowiedź: `{inDevelopment: {active: bool}, copyrights: tekst, isUsingDosBox: bool, technologies: [], releaseStatus: tekst, description: tekst, size: liczba, overview: tekst, featuresDescription: tekst, additionalRequirements: tekst, _links: {self: {href}, store: {href}, support: {href}, forum: {href}, icon: {href}, iconSquare: {href}, logo: {href}, boxArtImage: {href}, backgroundImage: {href}, galaxyBackgroundImage: {href}, isRequiredByGames: [{href}], isIncludedInGames: [{href, id, releaseStatus, isSecret}], isModifiedByGames: [{href, id, releaseStatus, isSecret, rule}]}, _embedded: {product: {isAvailableForSale, isVisibleInCatalog, isPreorder, isVisibleInAccount, id, title, isInstallable, globalReleaseDate, hasProductCard, gogReleaseDate…}, productType: tekst, localizations: [{_embedded}], videos: [{provider, videoId, thumbnailId, _links}], bonuses: [{id, name, type}], screenshots: [{_links}], publisher: {name, searchIndex}, publishers: [{name, searchIndex}], developers: [{name, searchIndex}], supportedOperatingSystems: [{operatingSystem, systemRequirements}], tags: [{id, name, level, slug}], properties: [{name, slug}], esrbRating: {category, contentDescriptors, ageRating}, pegiRating: {ageRating, contentDescriptors}, uskRating: {ageRating, category}, features: [{name, id}]…}}`

### GET `auth.gog.com/token`

- nagrań: 25 (GalaxyClient.exe, GalaxyCommunication.exe); kody: 200×25
- autoryzacja: podpisany adres
- parametry: `_gog_request_id`, `client_id`, `client_secret`, `grant_type`, `refresh_token`, `session_id`, `without_new_session`
- odpowiedź: `{access_token: tekst, expires_in: liczba, token_type: tekst, scope: tekst, session_id: tekst, refresh_token: tekst, user_id: tekst, id_token: tekst}`

### GET `catalog.gog.com/v1/catalog`

- nagrań: 1 (GalaxyClient.exe); kody: 200×1
- autoryzacja: Bearer – token użytkownika
- parametry: `countryCode`, `currencyCode`, `locale`, `offerIds`
- stronicowanie: `pages`, `productCount`
- odpowiedź: `{pages: liczba, currentlyShownProductCount: liczba, productCount: liczba, products: [{id: tekst, slug: tekst, features: [{name, slug}], screenshots: [tekst], userPreferredLanguage: null, releaseDate: tekst, storeReleaseDate: tekst, productType: tekst, title: tekst, coverHorizontal: tekst, coverVertical: tekst, logo: tekst, galaxyBackgroundImage: tekst, developers: [tekst], publishers: [tekst], operatingSystems: [tekst]…}], dreamlistGames: [], filters: {releaseDateRange: {min, max}, priceRange: {min, max, currency, decimalPlaces}, genres: [{name, slug}], languages: [{slug, name}], systems: [{slug, name}], tags: [{name, slug}], discounted: bool, features: [{slug, name}], releaseStatuses: [{slug, name}], types: [tekst], fullGenresList: [{name, slug, level}], fullTagsList: [{name, slug}]}, searchAlgo: tekst}`

### GET `cfg.gog.com/changelogs/8/master/{wersja}/{locale}.html.zip`

- nagrań: 45 (GalaxyUpdater.exe); kody: 200×45
- autoryzacja: brak

### GET `cfg.gog.com/desktop-galaxy-client/8/master/files-windows.json`

- nagrań: 3 (GalaxyUpdater.exe); kody: 200×3
- autoryzacja: brak
- odpowiedź: `{applicationType: tekst, baseURI: tekst, files: [{exists: bool, hash: tekst, path: tekst, resource: tekst, sha256: tekst, size: liczba, unsignedHash: tekst}], forceUpdate: bool, projectName: tekst, symlinks: [], timestamp: tekst, version: tekst}`

### GET `cfg.gog.com/desktop-galaxy-client/8/master/files-windows.json.sig`

- nagrań: 3 (GalaxyUpdater.exe); kody: 200×3
- autoryzacja: brak

### GET `cfg.gog.com/desktop-galaxy-client/config.json`

- nagrań: 21 (GalaxyClient.exe); kody: 200×1, 304×20
- autoryzacja: Bearer – token użytkownika, brak
- odpowiedź: `{status: tekst, channel: tekst, talkInterval: liczba, complainInterval: liczba, timestamp: liczba, downloadOrderRandomization: bool, downloadParallelization: liczba, downloadReceiveTimeout: liczba, updateGamePiecesCacheDelay: liczba, updateGamePiecesCacheInterval: liczba, externalPlatformSyncInterval: liczba, end_points: {files: tekst, products: tekst, users: tekst, auth: tekst, cdn: tekst, productsDetails: tekst, gameplay: tekst, gog-api: tekst, remoteConfig: tekst, redsights: tekst}, intervals: {quick: liczba, presence: liczba, short: liczba, normal: liczba, selfUpdateCheck: liczba, long: liczba, eternity: liczba, allProductDetails: liczba}, cloudSyncControl: {periodicPermil: liczba, userActionPermil: liczba, enableLocalFileDeletion: bool}, oldProductDetailsCachePurgePermil: liczba, checkPluginUpdateInterval: liczba…}`

### GET `cfg.gog.com/desktop-galaxy-commservice/8/master/files-windows.json`

- nagrań: 3 (GalaxyUpdater.exe); kody: 200×3
- autoryzacja: brak
- odpowiedź: `{applicationType: tekst, baseURI: tekst, files: [{exists: bool, hash: tekst, path: tekst, resource: tekst, sha256: tekst, size: liczba, unsignedHash: tekst}], forceUpdate: bool, projectName: tekst, symlinks: [], timestamp: tekst, version: tekst}`

### GET `cfg.gog.com/desktop-galaxy-commservice/8/master/files-windows.json.sig`

- nagrań: 3 (GalaxyUpdater.exe); kody: 200×3
- autoryzacja: brak

### GET `cfg.gog.com/desktop-galaxy-overlay/8/master/files-windows.json`

- nagrań: 3 (GalaxyUpdater.exe); kody: 200×3
- autoryzacja: brak
- odpowiedź: `{applicationType: tekst, baseURI: tekst, files: [{exists: bool, hash: tekst, path: tekst, resource: tekst, sha256: tekst, size: liczba, unsignedHash: null}], forceUpdate: bool, projectName: tekst, symlinks: [], timestamp: tekst, version: tekst}`

### GET `cfg.gog.com/desktop-galaxy-overlay/8/master/files-windows.json.sig`

- nagrań: 3 (GalaxyUpdater.exe); kody: 200×3
- autoryzacja: brak

### GET `cfg.gog.com/desktop-galaxy-peer/8/master/files-windows.json`

- nagrań: 3 (GalaxyUpdater.exe); kody: 200×3
- autoryzacja: brak
- odpowiedź: `{applicationType: tekst, baseURI: tekst, files: [{hash: tekst, path: tekst, resource: tekst, sha256: tekst, size: liczba}], forceUpdate: bool, projectName: tekst, symlinks: [], timestamp: tekst, version: tekst}`

### GET `cfg.gog.com/desktop-galaxy-peer/8/master/files-windows.json.sig`

- nagrań: 3 (GalaxyUpdater.exe); kody: 200×3
- autoryzacja: brak

### GET `cfg.gog.com/desktop-galaxy-updater/8/master/files-windows.json.sig`

- nagrań: 4 (GalaxyUpdater.exe); kody: 200×4
- autoryzacja: brak

### GET `chat.gog.com/users/{id}/friends_main`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{items: [{user_id: tekst, username: tekst, is_employee: bool, friend_status: tekst, images: {medium, medium_2x}, room: {id, participants, second_participant, name, last_active, unread_messages_count, is_employee, participant_banned, state}}]}`

### GET `chat.gog.com/users/{id}/invitations`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{items: []}`

### GET `cloudstorage.gog.com/v1/{id}/{id}`

- nagrań: 13 (GalaxyCommunication.exe); kody: 200×13
- autoryzacja: Bearer – token gry
- parametry: `_gog_request_id`, `limit`
- stronicowanie: `limit`
- odpowiedź: `[{bytes: liczba, last_modified: tekst, hash: tekst, name: tekst, content_type: tekst}]`

### POST `cloudstorage.gog.com/v1/{id}/{id}`

- nagrań: 1 (GalaxyCommunication.exe); kody: 201×1
- autoryzacja: Bearer – token gry
- parametry: `_gog_request_id`

### GET `cloudstorage.gog.com/v1/{id}/{id}/{ścieżka pliku}`

- nagrań: 3 (GalaxyCommunication.exe); kody: 200×3
- autoryzacja: Bearer – token gry
- parametry: `_gog_request_id`

### PUT `cloudstorage.gog.com/v1/{id}/{id}/{ścieżka pliku}`

- nagrań: 1 (GalaxyCommunication.exe); kody: 100×1
- autoryzacja: Bearer – token gry
- parametry: `_gog_request_id`
- treść żądania: `tekst/formularz`

### GET `cloudstorage.gog.com/v2/users/{id}/containers`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- parametry: `limit`, `page`
- stronicowanie: `limit`, `page`
- odpowiedź: `{pagination: {page: liczba, limit: liczba, pages: liczba}, items: [{games: [{id, quota}], container: {size, files, space_id, quota}}]}`

### GET `content-system.gog.com/dependencies/repository`

- nagrań: 7 (GalaxyClient.exe); kody: 200×5, ?×2
- autoryzacja: brak
- parametry: `_version`, `generation`
- odpowiedź: `{repository_manifest_urls: [{endpoint_name: tekst, url: tekst, url_format: tekst, parameters: {}, priority: liczba, max_fails: liczba, supports_generation: [liczba], fallback_only: bool}], urls: [{endpoint_name: tekst, url: tekst, url_format: tekst, parameters: {}, priority: liczba, max_fails: liczba, supports_generation: [liczba], fallback_only: bool}], build_id: tekst, generation: liczba}`

### GET `content-system.gog.com/open_link`

- nagrań: 7 (GalaxyClient.exe); kody: 200×3, ?×4
- autoryzacja: brak
- parametry: `_version`, `generation`, `path`
- odpowiedź: `{link: tekst}`

### HEAD `content-system.gog.com/open_link/download`

- nagrań: 21 (GalaxyClient.exe); kody: 302×20, ?×1
- autoryzacja: brak
- parametry: `path`

### GET `content-system.gog.com/products/{id}/os/windows/builds`

- nagrań: 40 (GalaxyClient.exe); kody: 200×1, 304×29, ?×10
- autoryzacja: Bearer – token użytkownika
- parametry: `_version`, `generation`
- stronicowanie: `total_count`
- odpowiedź: `{total_count: liczba, count: liczba, items: [{build_id: tekst, product_id: tekst, os: tekst, branch: null, version_name: tekst, tags: [tekst], public: bool, date_published: tekst, generation: liczba, urls: [{endpoint_name, url, url_format, parameters, priority, max_fails, supports_generation, fallback_only}]}], has_private_branches: bool}`

### GET `content-system.gog.com/products/{id}/secure_link`

- nagrań: 2 (GalaxyClient.exe); kody: ?×2
- autoryzacja: Bearer – token użytkownika
- parametry: `_version`, `generation`, `path`

### GET `embed.gog.com/api/news`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- parametry: `language_code`, `limit`
- stronicowanie: `limit`, `next_page_token`, `page_token`, `total_count`
- odpowiedź: `{total_count: liczba, limit: liczba, page_token: liczba, next_page_token: liczba, items: [{id: liczba, title: tekst, slug: tekst, link: tekst, links: {website, client}, body: tekst, publish_date: tekst, language: tekst, comments_count: liczba, forum_thread_link: tekst, images: {small, big}}]}`

### GET `embed.gog.com/api/v1/activities/users/{id}/games/{id}`

- nagrań: 1 (GalaxyClient.exe); kody: 200×1
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{items: [], paging: {cursors: null}}`

### GET `embed.gog.com/cart`

- nagrań: 5 (GalaxyClient.exe); kody: 200×5
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{checksum: tekst, totalPrice: {amount: tekst, symbol: tekst, code: tekst, isZero: bool, rawAmount: liczba, formattedAmount: tekst, full: tekst, for_email: tekst}, cart: [], overallAgeLimit: liczba}`

### GET `embed.gog.com/user/data/games`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{owned: [liczba]}`

### GET `embed.gog.com/user/wishlist-available-only.json`

- nagrań: 5 (GalaxyClient.exe); kody: 200×5
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{wishlist: {<id>: bool}, checksum: tekst}`

### GET `embed.gog.com/userData.json`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{country: tekst, currencies: [{code: tekst, symbol: tekst}], selectedCurrency: {code: tekst, symbol: tekst}, preferredLanguage: {code: tekst, name: tekst}, ratingBrand: tekst, isLoggedIn: bool, checksum: {cart: null, games: tekst, wishlist: tekst, reviews_votes: null, games_rating: null}, updates: {messages: liczba, pendingFriendRequests: liczba, unreadChatMessages: liczba, products: liczba, forum: liczba, total: liczba}, userId: tekst, username: tekst, galaxyUserId: tekst, email: tekst, avatar: tekst, walletBalance: {currency: tekst, amount: liczba}, purchasedItems: {games: liczba, movies: liczba}, wishlistedItems: liczba…}`

### GET `external-accounts.gog.com/users/{id}/platform_login_sessions`

- nagrań: 4 (GalaxyClient.exe); kody: 200×4
- autoryzacja: Bearer – token użytkownika
- stronicowanie: `total_count`
- odpowiedź: `{total_count: liczba, items: [{platform: tekst, login_date: liczba, external_user_id: tekst, payload: {}, username: tekst, trusted: bool}]}`

### GET `external-users.gog.com/users/{id}/external_users`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- stronicowanie: `limit`, `page_token`
- odpowiedź: `{limit: liczba, page_token: tekst, items: []}`

### GET `galaxy-library.gog.com/users/{id}/games/{id}/friends_owning_game`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{items: [{user_id: tekst, game_releases: [{platform_id, external_id}]}]}`

### GET `galaxy-library.gog.com/users/{id}/platforms/gog/external_releases/{id}`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{platform_id: tekst, external_id: tekst, origin: tekst, title: null, my_sorting_title: null, generated_sorting_title: null, summary: null, genres: null, themes: null, tags: null, my_rating: null, date_created: liczba, owned_since: liczba, hidden: bool, comment: null, certificate: tekst…}`

### GET `galaxy-library.gog.com/users/{id}/releases`

- nagrań: 3 (GalaxyClient.exe); kody: 200×3
- autoryzacja: Bearer – token użytkownika
- stronicowanie: `limit`, `total_count`
- odpowiedź: `{total_count: liczba, limit: liczba, items: [{platform_id: tekst, external_id: tekst, origin: tekst, title: null, my_sorting_title: null, generated_sorting_title: null, summary: null, genres: null, themes: null, tags: null, my_rating: null, date_created: liczba, owned_since: liczba, hidden: bool, comment: null, certificate: tekst…}]}`

### GET `galaxy-promos.gog.com/active/banners`

- nagrań: 2 (GalaxyClient.exe); kody: 200×1, 304×1
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{items: [{id: tekst, start_date: liczba, end_date: liczba, metrics_id: tekst, image_url: tekst, title: {de-DE, en-US, fr-FR, pl-PL}, description: {de-DE, en-US, fr-FR, pl-PL}, button_label: {de-DE, en-US, fr-FR, pl-PL}, promo_link: tekst, promo_link_open_target: tekst, countdown_enabled: bool, font_color: tekst, button_bg_color: tekst, button_font_color: tekst, filters: [], priority: liczba}]}`

### GET `gameplay.gog.com/clients/{id}/users/{id}/achievements`

- nagrań: 1 (GalaxyCommunication.exe); kody: 200×1
- autoryzacja: Bearer – token gry
- parametry: `_gog_request_id`
- stronicowanie: `limit`, `page_token`, `total_count`
- odpowiedź: `{total_count: liczba, limit: liczba, page_token: tekst, items: [{achievement_id: tekst, achievement_key: tekst, visible: bool, name: tekst, description: tekst, image_url_unlocked: tekst, image_url_locked: tekst, rarity: liczba, date_unlocked: null, rarity_level_description: tekst, rarity_level_slug: tekst}], achievements_mode: tekst}`

### GET `gameplay.gog.com/clients/{id}/users/{id}/stats`

- nagrań: 1 (GalaxyCommunication.exe); kody: 200×1
- autoryzacja: Bearer – token gry
- parametry: `_gog_request_id`
- stronicowanie: `total_count`
- odpowiedź: `{total_count: liczba, items: []}`

### GET `gameplay.gog.com/external_releases/{grk}/achievements`

- nagrań: 279 (GalaxyClient.exe); kody: 200×28, 304×251
- autoryzacja: Bearer – token użytkownika
- parametry: `page_token`
- stronicowanie: `limit`, `page_token`
- odpowiedź: `{limit: liczba, page_token: tekst, items: [{id: tekst, release_per_platform_id: tekst, api_key: tekst, name: tekst, description: tekst, locale: tekst, is_localized: bool, image_unlocked_url: tekst, image_locked_url: tekst, visible: bool, rarity: liczba, rarity_level_slug: tekst}]}`

### GET `gameplay.gog.com/external_releases/{grk}/achievements_stats`

- nagrań: 276 (GalaxyClient.exe); kody: 304×276
- autoryzacja: Bearer – token użytkownika

### GET `gameplay.gog.com/external_releases/{grk}/users/{id}/achievements`

- nagrań: 5 (GalaxyClient.exe); kody: 200×5
- autoryzacja: Bearer – token użytkownika
- stronicowanie: `limit`, `page_token`
- odpowiedź: `{limit: liczba, page_token: tekst, items: []}`

### GET `gameplay.gog.com/external_releases/{grk}/users/{id}/sessions_sum`

- nagrań: 5 (GalaxyClient.exe); kody: 200×5
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{time_sum: liczba, last_played_date: liczba}`

### POST `gameplay.gog.com/games/{id}/users/{id}/sessions`

- nagrań: 3 (GalaxyClient.exe); kody: 201×3
- autoryzacja: Bearer – token użytkownika
- treść żądania: `{session_date: liczba, time: liczba}`
- odpowiedź: `{id: tekst, time: liczba}`

### GET `gameplay.gog.com/users/{id}/external_achievements`

- nagrań: 2 (GalaxyClient.exe); kody: 304×2
- autoryzacja: Bearer – token użytkownika
- parametry: `platform`

### GET `gameplay.gog.com/users/{id}/external_achievements_stats`

- nagrań: 5 (GalaxyClient.exe); kody: 304×5
- autoryzacja: Bearer – token użytkownika

### GET `gameplay.gog.com/users/{id}/external_game_time_stats`

- nagrań: 3 (GalaxyClient.exe); kody: 304×3
- autoryzacja: Bearer – token użytkownika
- parametry: `_version`

### GET `gameplay.gog.com/users/{id}/games/{id}/friends_recent_activity`

- nagrań: 5 (GalaxyClient.exe); kody: 200×5
- autoryzacja: Bearer – token użytkownika
- parametry: `_version`
- odpowiedź: `{items: [{user_id: tekst, game_releases: [{release_per_platform_id, game_time, achievements_stats, last_played_date}]}], game_stats: {average_game_time: liczba, average_unlocked_achievements: liczba}, releases_stats: []}`

### GET `gameplay.gog.com/users/{id}/touches`

- nagrań: 11 (GalaxyClient.exe); kody: 200×10, ?×1
- autoryzacja: Bearer – token użytkownika
- stronicowanie: `limit`, `page_token`
- odpowiedź: `{limit: liczba, page_token: tekst, items: [{release_per_platform_id: tekst, date_touched: liczba}]}`

### GET `gamesdb.gog.com/platforms/gog/external_releases/4`

- nagrań: 2 (GalaxyClient.exe); kody: 304×2
- autoryzacja: Bearer – token użytkownika

### GET `gamesdb.gog.com/platforms/gog/external_releases/5`

- nagrań: 2 (GalaxyClient.exe); kody: 304×2
- autoryzacja: Bearer – token użytkownika

### GET `gamesdb.gog.com/platforms/gog/external_releases/{id}`

- nagrań: 362 (GalaxyClient.exe); kody: 200×36, 302×6, 304×320
- autoryzacja: Bearer – token użytkownika, brak
- parametry: `sso_success`
- odpowiedź: `{id: tekst, game_id: tekst, platform_id: tekst, external_id: tekst, dlcs_ids: [], dlcs: [], parent_id: tekst, supported_operating_systems: [{slug: tekst, name: tekst}], available_languages: [{code: tekst}], first_release_date: null, game: {id: tekst, parent_id: tekst, dlcs_ids: [], mods_ids: [], first_release_date: null, releases: [{id, platform_id, external_id, release_per_platform_id, availability}], title: {*, en-US}, sorting_title: {*, en-US}, type: tekst, developers_ids: [], developers: [], publishers_ids: [], publishers: [], genres_ids: [tekst], genres: [{id, name, slug}], themes_ids: [tekst]…}, title: {*: tekst, en-US: tekst}, sorting_title: {*: tekst, en-US: tekst}, type: tekst, summary: {*: tekst, en-US: tekst}, videos: []…}`

### GET `gamesdb.gog.com/platforms/steam/external_releases/{id}`

- nagrań: 8 (GalaxyClient.exe); kody: 304×8
- autoryzacja: Bearer – token użytkownika

### GET `gamesdb.gog.com/updated_releases`

- nagrań: 1 (GalaxyClient.exe); kody: 200×1
- autoryzacja: brak
- parametry: `updated_since`
- stronicowanie: `limit`, `page_token`
- odpowiedź: `{limit: liczba, page_token: tekst, items: [{release_id: liczba, platform_id: tekst, external_id: tekst, date_updated: liczba}]}`

### GET `gog-cdn-fastly.gog.com/content-system/v2/dependencies/meta/{aa}/{bb}/{hash}`

- nagrań: 12 (GalaxyClient.exe); kody: 200×5, 304×2, ?×5
- autoryzacja: brak
- odpowiedź: `{depot: {items: [{chunks, path, sha256, type}]}, version: liczba}`

### GET `gog-cdn-fastly.gog.com/content-system/v2/dependencies/store/{aa}/{bb}/{hash}`

- nagrań: 33 (GalaxyClient.exe); kody: 206×31, ?×2
- autoryzacja: brak

### HEAD `gog-cdn-fastly.gog.com/content-system/v2/eulas/custom_eula/{id}/windows/eula_en-US`

- nagrań: 3 (GalaxyClient.exe); kody: 404×3
- autoryzacja: brak

### HEAD `gog-cdn-fastly.gog.com/content-system/v2/eulas/custom_eula/{id}/windows/eula_pl-PL`

- nagrań: 3 (GalaxyClient.exe); kody: 404×3
- autoryzacja: brak

### HEAD `gog-cdn-fastly.gog.com/content-system/v2/eulas/dependencies/DOSBox074_2CS/{plik}`

- nagrań: 6 (GalaxyClient.exe); kody: 404×6
- autoryzacja: brak

### GET `gog-cdn-fastly.gog.com/content-system/v2/eulas/eula_pl-PL`

- nagrań: 2 (GalaxyClient.exe); kody: ?×2
- autoryzacja: Bearer – token użytkownika

### HEAD `gog-cdn-fastly.gog.com/content-system/v2/eulas/eula_pl-PL`

- nagrań: 3 (GalaxyClient.exe); kody: 200×3
- autoryzacja: brak

### HEAD `gog-cdn-fastly.gog.com/content-system/v2/eulas/{id}/windows/eula_en-US`

- nagrań: 3 (GalaxyClient.exe); kody: 404×2, ?×1
- autoryzacja: brak

### HEAD `gog-cdn-fastly.gog.com/content-system/v2/eulas/{id}/windows/eula_pl-PL`

- nagrań: 3 (GalaxyClient.exe); kody: 404×3
- autoryzacja: brak

### GET `gog-cdn-fastly.gog.com/content-system/v2/meta/{aa}/{bb}/{hash}`

- nagrań: 21 (GalaxyClient.exe); kody: 200×10, 304×6, ?×5
- autoryzacja: brak
- odpowiedź: `{baseProductId: tekst, buildId: tekst, clientId: tekst, clientSecret: tekst, dependencies: [tekst], depots: [{compressedSize: liczba, languages: [tekst], manifest: tekst, productId: tekst, size: liczba}], installDirectory: tekst, offlineDepot: {compressedSize: liczba, languages: [tekst], manifest: tekst, productId: tekst, size: liczba}, platform: tekst, products: [{name: tekst, productId: tekst, temp_arguments: tekst, temp_executable: tekst}], scriptInterpreter: bool, tags: [tekst], version: liczba}`

### GET `gog-cdn-fastly.gog.com/{token}/content-system/v2/store/{id}/{aa}/{bb}/{hash}`

- nagrań: 54 (GalaxyClient.exe); kody: 206×48, ?×6
- autoryzacja: podpisany adres
- odpowiedź: `{buildId: tekst, clientId: tekst, gameId: tekst, language: tekst, languages: [tekst], name: tekst, playTasks: [{arguments: tekst, category: tekst, isPrimary: bool, languages: [tekst], name: tekst, path: tekst, type: tekst, workingDir: tekst}], rootGameId: tekst, version: liczba}`

### GET `gog-cdn.gcdn.co/content-system/v2/dependencies/meta/{aa}/{bb}/{hash}`

- nagrań: 3 (GalaxyClient.exe); kody: 200×1, 304×2
- autoryzacja: brak
- odpowiedź: `{depots: [{compressedSize: liczba, dependencyId: tekst, executable: {arguments, path}, internal: bool, languages: [tekst], manifest: tekst, readableName: tekst, signature: tekst, size: liczba}]}`

### GET `gog-cdn.gcdn.co/content-system/v2/meta/{aa}/{bb}/{hash}`

- nagrań: 20 (GalaxyClient.exe); kody: 200×16, 304×4
- autoryzacja: brak
- odpowiedź: `{baseProductId: tekst, buildId: tekst, clientId: tekst, clientSecret: tekst, dependencies: [tekst], depots: [{compressedSize: liczba, languages: [tekst], manifest: tekst, productId: tekst, size: liczba}], installDirectory: tekst, offlineDepot: {compressedSize: liczba, languages: [tekst], manifest: tekst, productId: tekst, size: liczba}, platform: tekst, products: [{name: tekst, productId: tekst, temp_arguments: tekst, temp_executable: tekst}], scriptInterpreter: bool, tags: [tekst], version: liczba}`

### GET `notifications.gog.com/clients/{id}/users/{id}/notifications`

- nagrań: 4 (GalaxyClient.exe); kody: 200×4
- autoryzacja: Bearer – token użytkownika
- parametry: `types`
- odpowiedź: `{items: [{id: tekst, consumed: bool, type: tekst, payload: tekst, unique_key: null, counter: null, is_consumable: bool, is_broadcast: bool, date_created: tekst, date_updated: tekst, date_consumed: null, date_expiration: tekst}]}`

### GET `patrons.gog.com/v1/patrons`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- parametry: `galaxyUserIds`
- odpowiedź: `{patrons: []}`

### GET `presence.gog.com/statuses`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- parametry: `user_id`
- stronicowanie: `limit`, `total_count`
- odpowiedź: `{total_count: liczba, limit: liczba, items: []}`

### GET `presence.gog.com/users/{id}/status`

- nagrań: 2 (GalaxyClient.exe); kody: 200×1, 404×1
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{data: {}, user_id: tekst, client_id: tekst, version: tekst, presence: tekst}`

### POST `presence.gog.com/users/{id}/status`

- nagrań: 41 (GalaxyClient.exe); kody: 204×41
- autoryzacja: Bearer – token użytkownika
- treść żądania: `{application_type: tekst, force_update: bool, presence: tekst, version: tekst}`

### GET `pricing.gog.com/v1/products/lowest_price_before_discount`

- nagrań: 59 (GalaxyClient.exe); kody: 200×59
- autoryzacja: brak
- parametry: `countryCode`, `currencyCode`, `productIds`
- odpowiedź: `{lowestPrice: {<id>: liczba}}`

### GET `pricing.gog.com/v1/products/personalized_prices`

- nagrań: 59 (GalaxyClient.exe); kody: 200×59
- autoryzacja: Bearer – token użytkownika
- parametry: `countryCode`, `currencyCode`, `productIds`
- odpowiedź: `{prices: [{productId: tekst, discount: {id, basisPoints}, price: {basePrice, finalPrice}}]}`

### GET `recommendations-api.gog.com/v1/dlcs/{id}`

- nagrań: 3 (GalaxyClient.exe); kody: 200×3
- autoryzacja: Bearer – token użytkownika
- parametry: `country_code`, `currency`, `limit`, `user_id`
- stronicowanie: `limit`
- odpowiedź: `{user: null, context: tekst, strategy: null, request_id: tekst, products: []}`

### GET `recommendations-api.gog.com/v1/recommendations/galaxy_generic`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- parametry: `country_code`, `currency`, `limit`, `user_id`
- stronicowanie: `limit`
- odpowiedź: `{user: {user_id: liczba, country_code: null, language: tekst, cluster_id: null}, context: tekst, strategy: tekst, request_id: tekst, products: [{product_id: liczba, rating: liczba, details: {title, is_available, image_url, image_horizontal_url, store_url, feedback, included_in, includes_ids}, pricing: {currency, country, price, discount}}]}`

### GET `recommendations-api.gog.com/v1/recommendations/new_arrivals`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- parametry: `country_code`, `currency`, `limit`, `user_id`
- stronicowanie: `limit`
- odpowiedź: `{user: null, context: tekst, strategy: tekst, request_id: tekst, products: [{product_id: liczba, rating: liczba, details: {title, is_available, image_url, image_horizontal_url, store_url, feedback, included_in, includes_ids}, pricing: {currency, country, price, discount}}]}`

### GET `recommendations-api.gog.com/v1/recommendations/similar/{id}`

- nagrań: 3 (GalaxyClient.exe); kody: 200×3
- autoryzacja: Bearer – token użytkownika
- parametry: `country_code`, `currency`, `limit`, `user_id`
- stronicowanie: `limit`
- odpowiedź: `{user: null, context: tekst, strategy: null, request_id: tekst, products: [{product_id: liczba, rating: liczba, details: {title, is_available, image_url, image_horizontal_url, store_url, feedback, included_in, includes_ids}, pricing: {currency, country, price, discount, lowest_price_before_discount}}]}`

### GET `recommendations-api.gog.com/v1/recommendations/tags/`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- parametry: `country_code`, `currency`, `limit`, `mandatory_tags`, `n_tags`, `user_id`
- stronicowanie: `limit`
- odpowiedź: `{requested: [{tag: tekst, tag_id: liczba, tag_string_id: tekst, request_id: tekst, href: tekst, products: [{product_id, rating, details, pricing}]}], recommended: [{tag: tekst, tag_id: liczba, tag_string_id: tekst, request_id: tekst, href: tekst, products: [{product_id, rating, details, pricing}]}]}`

### GET `remote-config.gog.com/components/GOGGalaxyCommunicationService/clients/{id}`

- nagrań: 7 (GalaxyCommunication.exe); kody: 200×7
- autoryzacja: brak
- parametry: `_gog_request_id`, `component_version`, `context_region`
- odpowiedź: `{version: tekst, content: {crashreporter_enable: bool}, bases: [tekst]}`

### GET `remote-config.gog.com/components/galaxy_client`

- nagrań: 6 (GalaxyClient.exe); kody: 200×6
- autoryzacja: Bearer – token użytkownika, brak
- parametry: `component_version`
- odpowiedź: `{version: tekst, content: {experiments: [{id, finalVariant, variantCount}], disabled_features: []}, bases: []}`

### GET `remote-config.gog.com/components/galaxy_client/clients/{id}`

- nagrań: 11 (GalaxyClient.exe); kody: 200×11
- autoryzacja: brak
- parametry: `component_version`
- odpowiedź: `{version: tekst, content: {MacOS: {overlay, cloudStorage}, Windows: {overlay, cloudStorage}, cloudStorage: {quota}}, bases: []}`

### GET `remote-config.gog.com/components/galaxy_plugins`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: brak
- parametry: `component_version`
- odpowiedź: `{version: tekst, content: {plugins: [{url, guid, name, rank, stars, author, popular, version, installs, platform…}]}, bases: []}`

### GET `remote-config.gog.com/components/galaxy_updater`

- nagrań: 6 (GalaxyUpdater.exe); kody: 200×6
- autoryzacja: brak
- parametry: `component_version`
- odpowiedź: `{version: tekst, content: {MacOS: {minimum_os, cpu_architectures}, Windows: {minimum_os, minimum_bitness}}, bases: []}`

### GET `reviews.gog.com/v1/products/{id}/averageRating`

- nagrań: 5 (GalaxyClient.exe); kody: 200×5
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{value: liczba, count: liczba}`

### GET `reviews.gog.com/v1/products/{id}/reviews`

- nagrań: 11 (GalaxyClient.exe); kody: 200×10, ?×1
- autoryzacja: Bearer – token użytkownika
- stronicowanie: `_links`, `limit`, `page`, `pages`
- odpowiedź: `{page: liczba, limit: liczba, pages: liczba, reviewCount: liczba, ratingCount: liczba, overallAvgRating: liczba, filteredAvgRating: liczba, mostHelpful: null, isReviewable: bool, _links: {first: {href}, last: {href}, next: {href}, previous: {href}}, _embedded: {items: [{id, productId, content, reviewer, votes, date, creationDate, internalUpdateDate, rating, labels…}]}}`

### GET `sso.gog.com/session/relogin`

- nagrań: 6 (GalaxyClient.exe); kody: 302×6
- autoryzacja: Bearer – token użytkownika
- parametry: `redirect_url`

### GET `users.gog.com/users/{id}`

- nagrań: 2 (GalaxyClient.exe); kody: 200×2
- autoryzacja: Bearer – token użytkownika
- odpowiedź: `{id: tekst, username: tekst, created_date: tekst, avatar: {gog_image_id: tekst, small: tekst, small_2x: tekst, medium: tekst, medium_2x: tekst, large: tekst, large_2x: tekst, sdk_img_32: tekst, sdk_img_64: tekst, sdk_img_184: tekst, menu_small: tekst, menu_small_2: tekst, menu_big: tekst, menu_big_2: tekst}, is_employee: bool, tags: [], email: tekst, email_sha256_hash: tekst, roles: [tekst], status: liczba, last_active_at: tekst, checksum: tekst, settings: {allow_to_be_invited_by: tekst, allow_to_be_searched: bool, use_two_step_authentication: bool, use_two_factor_authentication: bool, allow_drm_products: bool}, password_set: bool, marketing_consent: bool}`

### GET `www.gog.com/api/news`

- nagrań: 2 (GalaxyClient.exe); kody: 302×2
- autoryzacja: Bearer – token użytkownika
- parametry: `language_code`, `limit`
- stronicowanie: `limit`

### GET `www.gog.com/api/v1/activities/users/{id}/games/{id}`

- nagrań: 1 (GalaxyClient.exe); kody: 302×1
- autoryzacja: Bearer – token użytkownika
