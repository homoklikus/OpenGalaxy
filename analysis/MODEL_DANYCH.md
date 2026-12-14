# Model danych GOG Galaxy 2.1.13.83

Generowane przez `analysis/tools/model_danych.py` z baz `C:\ProgramData\GOG.com\Galaxy\storage` laboratorium
i nagrań mostu. Tylko struktura – bez danych.

## Baza `etags-updater.db` (1 tabel)

- **ETags**: id 🔑 INTEGER, requestUrlHash TEXT, eTag TEXT, response BLOB, requestedAt TEXT

## Baza `etags.db` (1 tabel)

- **ETags**: id 🔑 INTEGER, requestUrlHash TEXT, eTag TEXT, response BLOB, requestedAt TEXT

## Baza `galaxy-2.0.db` (85 tabel)

- **Achievements**: gameReleaseKey TEXT, apikey TEXT, backendId TEXT, imageUnlockedUrl TEXT, imageLockedUrl TEXT, isVisible BOOLEAN, rarity REAL, raritySlug TEXT; FK: gameReleaseKey → ReleaseKeys.key
- **AvailableLanguages**: id 🔑 INTEGER, productId INTEGER, buildId INT64, languageId INTEGER; FK: productId → Products.id; languageId → Languages.id
- **AvailablePlugins**: pluginPlatform TEXT, pluginId TEXT, pluginSupportType TEXT, name TEXT, url TEXT, updateUrl TEXT, installed BOOLEAN, pythonVersion TEXT, rank INTEGER, stars INTEGER, author TEXT, authorUrl TEXT, installs INTEGER, bootType TEXT, description TEXT, lastUpdated TEXT, ratingCount INTEGER, pluginVersion TEXT, popular BOOLEAN, packageUrl TEXT; FK: pluginPlatform → Platforms.name
- **BaseModificationTargets**: productId INTEGER, languageId INTEGER, installationPath TEXT, buildId INT64, branch TEXT, areDlcsSelectedByUser BOOLEAN; FK: productId → ModificationTargets.productId; productId → AvailableLanguages.productId; buildId → AvailableLanguages.buildId; languageId → AvailableLanguages.languageId
- **Builds**: productId INTEGER, manifest TEXT, createdAt INT64; FK: productId → Products.id
- **CloudSavesConfiguration**: productId INTEGER, enabled BOOLEAN; FK: productId → ProductConfiguration.productId
- **CloudSavesLocations**: productId INTEGER, location TEXT, name TEXT, regex TEXT; FK: productId → CloudSavesConfiguration.productId
- **CloudSynchronisations**: productId INTEGER, lastSucceededOn TEXT, lastFailedOn TEXT; FK: productId → InstalledBaseProducts.productId
- **DelayedAutoUpdates**: productId INTEGER, runAfter TEXT; FK: productId → InstalledBaseProducts.productId
- **Dependencies**: id 🔑 INTEGER, dependencyName VARCHAR, path TEXT, argument VARCHAR, global BOOLEAN
- **DependencyDirectories**: id 🔑 INTEGER, installPath TEXT, dependencyId INTEGER; FK: dependencyId → Dependencies.id
- **DependencyFileChunkHashes**: productFileId INTEGER, compressedMd5 VARCHAR, compressedSize INTEGER, md5 VARCHAR, size BIGINT, offsetInDownloadLocation BIGINT, offsetInInstallLocation BIGINT; FK: productFileId → DependencyFiles.id
- **DependencyFiles**: id 🔑 INTEGER, installPath TEXT, dependencyId INTEGER, hash TEXT, fileAttribute TINYINT; FK: dependencyId → Dependencies.id
- **Details**: limitedDetailsId 🔑 INTEGER, availableLanguages TEXT, downloads TEXT, dlcDownloads TEXT, relatedProducts TEXT, dlcs TEXT, screenshots TEXT, videos TEXT, changelog TEXT, isPreorder BOOLEAN, releaseDate TEXT, description TEXT, slug TEXT, contentSystemCompatibility TEXT; FK: limitedDetailsId → LimitedDetails.id
- **Directories**: id 🔑 INTEGER, installPath TEXT, productId INTEGER; FK: productId → Products.id
- **DiskSizes**: gameReleaseKey TEXT, diskSize INT64, diskDrive TEXT; FK: gameReleaseKey → ReleaseKeys.key
- **DlcInstallationConfiguration**: baseId INTEGER, dlcId INTEGER, installWithBaseGame BOOLEAN; FK: dlcId → Products.id; baseId → InstallationConfiguration.productId
- **ExecutableSupportFileChunkHashes**: productFileId INTEGER, compressedMd5 VARCHAR, compressedSize INTEGER, md5 VARCHAR, size BIGINT, offsetInDownloadLocation BIGINT, offsetInInstallLocation BIGINT; FK: productFileId → ExecutableSupportFiles.id
- **ExecutableSupportFiles**: id 🔑 INTEGER, installPath TEXT, productId INTEGER, arguments VARCHAR, hash TEXT, hidden BOOLEAN; FK: productId → Products.id
- **Experiments**: id 🔑 TEXT, variantCount INTEGER, finalVariant INTEGER
- **ExternalAccounts**: userId INT64, externalPlatform TEXT, externalUserId TEXT, loggedInAt TEXT, userName TEXT; FK: externalPlatform → Platforms.name; userId → Users.id
- **ExternalGameCompatibilities**: pluginId INTEGER, gameReleaseKey TEXT, osCompatibilityId INTEGER; FK: osCompatibilityId → OsCompatibilities.id; gameReleaseKey → ReleaseKeys.key; pluginId → Plugins.id
- **FriendsRecentPlaySessions**: userId INT64, content TEXT, createdAt TEXT; FK: userId → Users.id
- **GameFileChunkHashes**: productFileId INTEGER, compressedMd5 VARCHAR, compressedSize BIGINT, md5 VARCHAR, size BIGINT, offsetInDownloadLocation BIGINT, offsetInInstallLocation BIGINT; FK: productFileId → GameFiles.id
- **GameFiles**: id 🔑 INTEGER, installPath TEXT, productId INTEGER, hash TEXT, fileAttribute TINYINT; FK: productId → Products.id
- **GamePieceCacheUpdateDates**: userId INT64, updateDate TEXT; FK: userId → Users.id
- **GamePieceTypes**: id 🔑 INTEGER, type TEXT
- **GamePieces**: releaseKey TEXT, gamePieceTypeId INTEGER, userId INT64, value TEXT, languageId INTEGER; FK: languageId → RecentClientLanguages.languageId; userId → Users.id; gamePieceTypeId → GamePieceTypes.id; releaseKey → ReleaseKeys.key
- **GameTimes**: userId INT64, releaseKey TEXT, minutesInGame INTEGER; FK: releaseKey → ReleaseKeys.key; userId → Users.id
- **ImportedLatestBuildIds**: productId INTEGER, buildId INT64; FK: productId → InstalledBaseProducts.productId
- **InstallationConfiguration**: productId INTEGER, installDlcsWithBaseGame BOOLEAN; FK: productId → ProductConfiguration.productId
- **InstalledBaseProducts**: productId INTEGER, generation INTEGER, languageId INTEGER, installationPath TEXT, installationId INT64, buildId INT64, branch TEXT, installationDate TEXT; FK: productId → InstalledProducts.productId; productId → AvailableLanguages.productId; buildId → AvailableLanguages.buildId; languageId → AvailableLanguages.languageId
- **InstalledExternalProducts**: id 🔑 INTEGER, platformId INTEGER, productId TEXT; FK: platformId → Platforms.id
- **InstalledProducts**: productId INTEGER; FK: productId → Products.id
- **Languages**: id 🔑 INTEGER, name TEXT, code TEXT
- **LastPlayedDates**: userId INT64, gameReleaseKey TEXT, lastPlayedDate TEXT; FK: gameReleaseKey → ReleaseKeys.key; userId → Users.id
- **LibraryReleases**: id 🔑 INTEGER, userId INT64, releaseKey TEXT; FK: userId → Users.id; releaseKey → ReleaseKeys.key
- **LicensedReleases**: libraryId INTEGER, isOwned BOOLEAN; FK: libraryId → LibraryReleases.id
- **LimitedDetails**: id 🔑 INTEGER, productId INTEGER, languageId INTEGER, is_production BOOLEAN, stored_at INT64, title TEXT, links TEXT, images TEXT; FK: languageId → Languages.id; productId → Products.id
- **LocalizedAchievements**: gameReleaseKey TEXT, apikey TEXT, name TEXT, description TEXT, languageId INTEGER, isLocalized BOOLEAN; FK: languageId → RecentClientLanguages.languageId; gameReleaseKey → Achievements.gameReleaseKey; apikey → Achievements.apikey
- **Manifests**: productId INTEGER, hash VARCHAR, manifest TEXT; FK: productId → Products.id
- **ManuallyUninstalledDlcs**: baseProductId INTEGER, dlcProductId INTEGER; FK: dlcProductId → Products.id; baseProductId → InstalledBaseProducts.productId
- **ModificationTargets**: productId INTEGER; FK: productId → Products.id
- **OsCompatibilities**: id 🔑 INTEGER, compatibility TEXT
- **OverlayConfiguration**: productId INTEGER, isSupported BOOLEAN, injectionMethod TEXT; FK: productId → ProductConfiguration.productId
- **OverlayConfigurationFlags**: productId INTEGER, flag TEXT; FK: productId → OverlayConfiguration.productId
- **PendingGameSessions**: id 🔑 INTEGER, userId INT64, gameReleaseKey TEXT, timeInGame INTEGER, sessionEnd TEXT; FK: gameReleaseKey → ReleaseKeys.key; userId → Users.id
- **PlatformConnections**: userId INT64, platform TEXT, connectionState TEXT; FK: platform → Platforms.name; userId → Users.id
- **Platforms**: id 🔑 INTEGER, name TEXT
- **PlayTaskLaunchParameters**: playTaskId INTEGER, executablePath TEXT, commandLineArgs TEXT, label TEXT; FK: playTaskId → PlayTasks.id
- **PlayTaskTypes**: id 🔑 INTEGER, type TEXT
- **PlayTasks**: id 🔑 INTEGER, gameReleaseKey TEXT, userId INT64, order INTEGER, typeId INTEGER, isPrimary BOOLEAN; FK: userId → Users.id; typeId → PlayTaskTypes.id; gameReleaseKey → ReleaseKeys.key
- **Plugins**: id 🔑 INTEGER, pluginPlatformId INTEGER, pluginUid TEXT; FK: pluginPlatformId → Platforms.id
- **ProductAuthorizations**: productId INTEGER, isProduction BOOLEAN, clientId TEXT, clientSecret TEXT, createdAt TEXT; FK: productId → Products.id
- **ProductConfiguration**: productId INTEGER, createdAt TEXT; FK: productId → Products.id
- **ProductDependencies**: productId INTEGER, dependencyId INTEGER; FK: dependencyId → Dependencies.id; productId → Products.id
- **ProductPurchaseDates**: gameReleaseKey TEXT, userId INT64, purchaseDate TEXT, addedDate TEXT; FK: userId → Users.id; gameReleaseKey → ReleaseKeys.key
- **ProductSettings**: gameReleaseKey 🔑 TEXT, selectedBuildId BIGINT, branch TEXT, password TEXT, autoUpdate BOOLEAN, cloudStorage BOOLEAN, overlay BOOLEAN, desktopShortcut BOOLEAN, customLaunchParameters BOOLEAN, selectedLaunchParameters INTEGER; FK: gameReleaseKey → ReleaseKeys.key
- **ProductStates**: productId INTEGER, installation INTEGER, operation INTEGER; FK: productId → Products.id
- **Products**: id 🔑 INTEGER, name TEXT, parentId INTEGER; FK: parentId → Products.id
- **ProductsToReleaseKeys**: externalId INTEGER, gogId INTEGER, releaseKey TEXT; FK: releaseKey → ReleaseKeys.key; gogId → Products.id; externalId → InstalledExternalProducts.id
- **QueryPieceParameterNames**: id 🔑 INTEGER, name TEXT
- **QueryPieceParameters**: queryPieceId INTEGER, parameterNameId INTEGER, value TEXT; FK: parameterNameId → QueryPieceParameterNames.id; queryPieceId → QueryPieces.id
- **QueryPieceTypes**: id 🔑 INTEGER, type TEXT
- **QueryPieces**: id 🔑 INTEGER, queryPieceTypeId INTEGER, userId INT64, value TEXT, createdAt TEXT; FK: queryPieceTypeId → QueryPieceTypes.id; userId → Users.id
- **RecentClientLanguages**: languageId INTEGER; FK: languageId → Languages.id
- **ReleaseKeys**: key 🔑 TEXT
- **ReleaseProperties**: releaseKey TEXT, isDlc INTEGER, isVisibleInLibrary INTEGER, gameId TEXT; FK: releaseKey → ReleaseKeys.key
- **SubscriptionReleases**: id 🔑 INTEGER, subscriptionId INTEGER, licenseId INTEGER; FK: licenseId → LicensedReleases.libraryId; subscriptionId → Subscriptions.id
- **Subscriptions**: id 🔑 INTEGER, name TEXT
- **SupportDirectories**: id 🔑 INTEGER, installPath TEXT, productId INTEGER; FK: productId → Products.id
- **SupportFileChunkHashes**: productFileId INTEGER, compressedMd5 VARCHAR, compressedSize BIGINT, md5 VARCHAR, size BIGINT, offsetInDownloadLocation BIGINT, offsetInInstallLocation BIGINT; FK: productFileId → SupportFiles.id
- **SupportFiles**: id 🔑 INTEGER, installPath TEXT, productId INTEGER, hash TEXT, fileAttribute TINYINT; FK: productId → Products.id
- **SymbolicLinks**: id 🔑 INTEGER, installPath TEXT, targetPath TEXT, productId INTEGER; FK: productId → Products.id
- **UnselectedDlcsForGameInstall**: baseProductId INTEGER, dlcProductId INTEGER; FK: dlcProductId → Products.id; baseProductId → BaseModificationTargets.productId
- **UserAchievements**: gameReleaseKey TEXT, userId INT64, apikey TEXT, unlockTime TEXT, isUnlocked BOOLEAN; FK: userId → Users.id; gameReleaseKey → Achievements.gameReleaseKey; apikey → Achievements.apikey
- **UserExperiments**: userId INT64, experimentId TEXT, assignedVariant INTEGER; FK: userId → Users.id; experimentId → Experiments.id
- **UserPlugins**: userId INT64, pluginId INTEGER; FK: pluginId → Plugins.id; userId → Users.id
- **UserRecentClientLanguages**: languageId INTEGER, userId INT64, lastUsed TEXT; FK: userId → Users.id; languageId → RecentClientLanguages.languageId
- **UserReleaseProperties**: userId INT64, releaseKey TEXT, isHidden BOOLEAN, hasTagsFetched BOOLEAN; FK: releaseKey → ReleaseKeys.key; userId → Users.id
- **UserReleaseTags**: userId INT64, releaseKey TEXT, tag TEXT; FK: releaseKey → UserReleaseProperties.releaseKey; userId → UserReleaseProperties.userId
- **Users**: id 🔑 INT64
- **WebCache**: id 🔑 INTEGER, releaseKey TEXT, userId INT64; FK: userId → Users.id; releaseKey → ReleaseKeys.key
- **WebCacheResourceTypes**: id 🔑 INTEGER, type TEXT
- **WebCacheResources**: webCacheId INTEGER, webCacheResourceTypeId INTEGER, filename TEXT; FK: webCacheResourceTypeId → WebCacheResourceTypes.id; webCacheId → WebCache.id

## Baza `jobs.db` (10 tabel)

- **CloudSavesBackupDownloadJobs**: jobId 🔑 INT64, gameName VARCHAR, productId VARCHAR, language VARCHAR, downloadProgress INT64
- **DBInfo**: version UINT16
- **ExtrasDownloadJobs**: jobId 🔑 INT64, gameName VARCHAR, productId VARCHAR, dlcId VARCHAR, extrasId VARCHAR, downloadTitle VARCHAR, language VARCHAR, downloadSize INT64, downloadProgress INT64, parentGameReleaseKey VARCHAR
- **ExtrasDownloadJobs_Files**: jobId 🔑 INT64, fileId 🔑 VARCHAR
- **GameActivationJobs**: jobId 🔑 INT64, gameName VARCHAR, gameId VARCHAR, activationPatchFilename VARCHAR, argument VARCHAR, fileMD5 VARCHAR, fileSize INT64, message VARCHAR, releaseDate VARCHAR, downloadSize INT64, downloadProgress INT64
- **InstallProductJobs**: jobId 🔑 INT64, gameName VARCHAR, productId INT64, languageCode VARCHAR, desktopShortcut BOOLEAN, autoUpdateEnabled BOOLEAN, selectedBranch VARCHAR, installationPrefix VARCHAR, downloadSize INT64, downloadProgress INT64, overallDownloadProgress INT64
- **InstallProductJobs_DLCs**: jobId 🔑 INT64, dlc 🔑 INT64
- **Jobs**: jobId 🔑 INT64, jobType INT16, jobOrderIndex INT64, operationPhase INTEGER
- **UpdateProductJobs**: jobId 🔑 INT64, gameName VARCHAR, productId INT64, languageCode VARCHAR, selectedBranch VARCHAR, buildId INT64, downloadSize INT64, patchingSize INT64, verificationSize INT64, downloadProgress INT64, patchingProgress INT64, verificationProgress INT64, overallDownloadProgress INT64, isVerifying BOOLEAN
- **UpdateProductJobs_DLCs**: jobId 🔑 INT64, dlc 🔑 INT64

## Kawałki danych gry (`GamesPiecesData`)

Front dostaje dane gry kawałkami: `{"Command":"GamesPiecesData","Arguments":{"<GameReleaseKey>":{"<typ>":…}}}`.
Te same kawałki leżą w bazie: `GamePieces` (wartość JSON) z typem z `GamePieceTypes`, kluczem gry `releaseKey`
i użytkownikiem. Lista typów z bazy; schemat wartości z nagrań (jeśli wystąpił).

- `allGameReleases`: `{releases: [tekst]}`
- `availableFeatures`: `{availableFeatures: [tekst]}`
- `availableOperations`: `{availableOperations: [tekst], unavailableOperations: {abortActivation: tekst, abortCloudSync: tekst, abortInstall: tekst, abortUpdate: tekst, changeBranch: tekst, changeBuild: tekst, changeCloudSaves: tekst, changeDlcs: tekst, changeLanguage: tekst, changeOverlay: tekst, importFolder: tekst, install: tekst, play: tekst, retry: tekst…}}`
- `changelog`: `{changelog: tekst}`
- `currentGameSession`: `{playTimeMinutes: null}`
- `currentVersion`: `{buildId: tekst, language: tekst, versionName: tekst}`
- `diskSize`: `{diskDrive: tekst, diskSize: liczba, state: tekst}`
- `dlcs`: `{dlcs: [tekst]}`
- `errors`: `{errors: []}`
- `featureSettings`: `{autoUpdateEnabled: bool, branchPassword: null, cloudStorageEnabled: bool, desktopShortcut: bool, overlayEnabled: bool, playTasks: [{commandLineArguments: tekst, executablePath: tekst, id: liczba, isPrimary: bool, label: tekst, type: tekst}], playTasksEnabled: bool, selectedBranch: null, selectedBuildId: null}`
- `friendsOwning`: `{items: [{user_id: tekst, game_releases: [{platform_id, external_id}]}]}`
- `goodies`: `{bonuses: [{gameReleaseKey: tekst, id: tekst, name: tekst, size: liczba}], installers: [{gameReleaseKey: tekst, id: tekst, language: tekst, name: tekst, os: tekst, size: liczba, version: tekst}], languagePacks: [], patches: []}`
- `images`: `{background: tekst, squareIcon: tekst, verticalCover: tekst}`
- `includedInProducts`: `{products: [{id: tekst, isSecret: bool, releaseStatus: tekst}]}`
- `installationDate`: `{timestamp: liczba}`
- `isDlc`: `{isDlc: bool}`
- `isVisibleInLibrary`: `{isVisibleInLibrary: bool}`
- `localState`: `{productInstallationState: tekst, productOperationState: tekst}`
- `localizations`: `{localizations: [{language: tekst, scopes: [tekst]}]}`
- `media`: `{artworks: [tekst], isFromProductsApi: bool, screenshots: [tekst], videos: [{name: null, provider: tekst, thumbnailId: tekst, videoId: tekst}]}`
- `meta`: `{criticsScore: liczba, developers: [tekst], genres: [tekst], publishers: [tekst], releaseDate: liczba, themes: [tekst]}`
- `myAchievements`: `{achievements: [{apiKey: tekst, backendId: tekst, dateUnlocked: null, description: tekst, imageLocked: tekst, imageUnlocked: tekst, isLocalized: bool, isUnlocked: bool, isVisible: bool, locale: tekst, name: tekst, rarity: liczba, raritySlug: tekst}]}`
- `myAchievementsCount`: `{all: liczba, unlocked: liczba}`
- `myFriendsActivity`: `{items: [{user_id: tekst, game_releases: [{release_per_platform_id, game_time, achievements_stats, last_played_date}]}], game_stats: {average_game_time: liczba, average_unlocked_achievements: liczba}, releases_stats: [{release_per_platform_id: tekst, users_played: liczba, achievements_count: liczba, average_unlocked_achievements_count: liczba}]}`
- `myIsHidden`: `{isHidden: bool}`
- `myLastPlayedDate`: `{myLastPlayedDate: null}`
- `myPlayTime`: `{myPlayTime: liczba}`
- `myRating`: `{myRating: null}`
- `myTags`: `{tags: null}`
- `originalGameLink`: `{target: tekst}`
- `originalImages`: `{background: tekst, squareIcon: tekst, verticalCover: tekst}`
- `originalMeta`: `{criticsScore: liczba, developers: [tekst], genres: [tekst], publishers: [tekst], releaseDate: liczba, themes: [tekst]}`
- `originalSortingTitle`: `{title: tekst}`
- `originalTitle`: `{title: tekst}`
- `osCompatibility`: `{supported: [{name: tekst, slug: tekst, versions: null}]}`
- `preferredLocalization`: `{localizations: [{language: tekst, scopes: [tekst]}]}`
- `price`: `{country: tekst, currency: tekst, discount: null, lowestPrice: null, price: {basePrice: liczba, finalPrice: liczba}}`
- `productLinks`: `{forum: tekst, productCard: tekst, support: tekst}`
- `reviewScore` – w bazie, nie wystąpił w nagraniach
- `sortingTitle`: `{isModifiedByUser: bool, title: tekst}`
- `storeFeatures`: `{features: [{id: tekst, name: tekst}]}`
- `storeImages`: `{horizontalCover: tekst, logo: tekst}`
- `storeMedia`: `{artworks: [], isFromProductsApi: bool, screenshots: [tekst], videos: []}`
- `storeOsCompatibility`: `{supported: [{name: tekst, slug: tekst}]}`
- `storeProductState`: `{state: tekst}`
- `storeTags`: `{tags: [{id: tekst, name: tekst}]}`
- `summary`: `{summary: tekst}`
- `title`: `{title: tekst}`

## Jak klient składa bibliotekę

Z nagrań i własnej implementacji (`og-core`):
- lista wydań: `galaxy-library.gog.com/users/{id}/releases` (gry GOG i podłączonych platform: `platform_id`,
  `external_id`, `hidden`, `date_created`, `owned_since`, `certificate`), stronicowanie `limit`/`total_count`;
  w bazie trafia do `LibraryReleases` (użytkownik + `releaseKey` = `<platforma>_<id>`);
- opis gry: `gamesdb.gog.com/platforms/{platforma}/external_releases/{id}` → kawałki `meta`, `images`, `title`…;
- czas gry: `gameplay.gog.com/users/{id}/external_game_time_stats` (stronicowanie po `page_token`) → `myPlayTime`,
  `myLastPlayedDate`;
- widoczność na liście: kawałki `isVisibleInLibrary`, `isDlc`, `myIsHidden`;
- zainstalowane gry GOG: `InstalledBaseProducts` (ścieżka, build, gałąź, język) + kawałek `localState`.
