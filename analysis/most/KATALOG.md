# Katalog poleceń mostu `legacy` (GOG Galaxy 2.1.13.83)

Źródło: statycznie z `web/client.js` (`ApiConst.*`, `EventsConst.external.client`). Format wiadomości:
`{"Command": "<Nazwa>", "Arguments": {...}}`. Front → natywny: `window.sendToClient(json)`;
natywny → front: sygnał `legacy.nativeCommandReceived(json)`.

Kolumna *Argumenty* uzupełniana z nagrań (`lab/mcp/siec/most-*.jsonl`).

<!-- argumenty: 11 z nagrań, 75 z client.js, 43 bez opisu (nieużywane w client.js albo przekazywane w całości) -->

## Natywny → front (71)

| Polecenie | Stała w client.js | Argumenty | Status |
|---|---|---|---|
| `ActivityFeed` | `ApiConst.ACTIVITY_FEED` | `{content: tekst, gameReleaseKey: tekst, reason: tekst, responseCode: liczba}` | nagrane |
| `BrowserDestroyed` | `ApiConst.BROWSER_DESTOYED` |  | statycznie |
| `BuildPreviewData` | `ApiConst.BUILD_PREVIEW_DATA` | `{availableLanguages: {inGame, languages}, branch: null, branchPassword: null, buildId: null, dlcs: [], gameReleaseKey: tekst}` | nagrane |
| `BuildsListPreviewData` | `ApiConst.BUILDS_LIST_PREVIEW_DATA` | `{branchPassword: null, builds: [{branch, buildId, datePublished, isPublic, versionName}], gameReleaseKey: tekst, hasPrivateBranches: bool}` | nagrane |
| `CampaignParamsForLogin` | `ApiConst.CAMPAIGN_PARAMS_FOR_LOGIN` | `{}` (z kodu obsługi) | statycznie |
| `ChatOpenRoom` | `ApiConst.CHAT_OPEN_ROOM` | `{}` (z kodu obsługi) | statycznie |
| `CloudSyncConflict` | `ApiConst.CLOUD_SYNC_CONFLICT` | `{}` (z kodu obsługi) | statycznie |
| `CloudSyncFinished` | `ApiConst.CLOUD_SYNC_FINISHED` | `{ProductId: tekst}` | nagrane |
| `CloudSyncQuotaExceededOnStartPlaying` | `ApiConst.CLOUD_SYNC_QUOTA_EXCEEDED_ON_PLAY_START` | `{}` (z kodu obsługi) | statycznie |
| `CloudSyncQuotaExceededOnStopPlaying` | `ApiConst.CLOUD_SYNC_QUOTA_EXCEEDED_ON_PLAY_STOP` | `{}` (z kodu obsługi) | statycznie |
| `CloudSyncQuotaExceededOnUninstall` | `ApiConst.CLOUD_SYNC_QUOTA_EXCEEDED_ON_UNINSTALL` | `{}` (z kodu obsługi) | statycznie |
| `CloudSyncUpdate` | `ApiConst.CLOUD_SYNC_UPDATE` |  | statycznie |
| `DesktopNotificationResponse` | `ApiConst.DESKTOP_NOTIFICATION_RESPONSE` |  | statycznie |
| `DisplayInteractiveNotification` | `ApiConst.DISPLAY_INTERACTIVE_NOTIFICATION` |  | statycznie |
| `DisplaySimpleNotification` | `ApiConst.DISPLAY_SIMPLE_NOTIFICATION` |  | statycznie |
| `EditTagsFailed` | `ApiConst.EDIT_TAGS_FAILED` | `{}` (z kodu obsługi) | statycznie |
| `EditTagsSucceeded` | `ApiConst.EDIT_TAGS_SUCCEEDED` | `{}` (z kodu obsługi) | statycznie |
| `EulaResponse` | `ApiConst.EULA_RESPONSE` | `{}` (z kodu obsługi) | statycznie |
| `ExecutableSelected` | `ApiConst.EXECUTABLE_SELECTED` | `{}` (z kodu obsługi) | statycznie |
| `ExternalAccounts` | `ApiConst.EXTERNAL_ACCOUNTS` |  | statycznie |
| `FetchInstallationData` | `ApiConst.FETCH_INSTALLATION_DATA` | `{data: {GameReleaseKey, eulas, icon, inGameLanguages, languages, ownership, paths, requestedBuildId…}, status: bool}` | nagrane |
| `FrameLoadEvent` | `ApiConst.FRAME_LOAD_EVENT` |  | statycznie |
| `FriendsRecentPlaySessionsData` | `ApiConst.FRIENDS_RECENT_PLAY_SESSIONS_DATA` | `{}` (z kodu obsługi) | statycznie |
| `FrontendRequestFailed` | `ApiConst.FRONTEND_REQUEST_FAILED` |  | statycznie |
| `GalaxyUpdateStateChange` | `ApiConst.GALAXY_UPDATE_STATE_CHANGE` | `{}` (z kodu obsługi) | statycznie |
| `GameLayoutCommand` | `ApiConst.GAME_LAYOUT_COMMAND` |  | statycznie |
| `GamePlayingState` | `ApiConst.GAME_PLAYING_STATE` |  | statycznie |
| `GameSessionFinished` | `ApiConst.GAME_SESSION_FINISHED` | `{}` (z kodu obsługi) | statycznie |
| `GameUpdateStateChange` | `ApiConst.GAME_UPDATE_STATE_CHANGE` | `{}` (z kodu obsługi) | statycznie |
| `GamesDataById` | `ApiConst.GAMES_DATA_BY_ID` | `{}` (z kodu obsługi) | statycznie |
| `GamesDataForQuery` | `ApiConst.GAMES_DATA_FOR_QUERY` |  | statycznie |
| `GamesPiecesData` | `ApiConst.GAMES_PIECES_DATA` | `{<GameReleaseKey>: {allGameReleases, currentGameSession, currentVersion, errors, featureSettings, media, originalImages, summary}}` | nagrane |
| `HistogramData` | `ApiConst.HISTOGRAM_DATA` | `{}` (z kodu obsługi) | statycznie |
| `Initialize` | `ApiConst.INITIALIZE` | `{}` (z kodu obsługi) | statycznie |
| `InstalledGameReleaseKeys` | `ApiConst.INSTALLED_GAME_RELEASE_KEYS` | `{GameReleaseKeys: [tekst], UpdateType: tekst}` | nagrane |
| `JobQueueStateChanged` | `ApiConst.JOB_STATE_CHANGED` | `{IsBandwidthLimitActive: bool, Jobs: [{DownloadSize, GameReleaseKey, JobId, Name, PatchSize, Phase, Progress, RemainingDownloadSize…}], PauseReasons: [], RemainingSize: liczba, Speed: liczba, TotalSize: liczba, UpdateReason: tekst}` | nagrane |
| `NativeUpdateButtonClicked` | `ApiConst.NATIVE_UPDATE_BUTTON_CLICKED` | `{}` (z kodu obsługi) | statycznie |
| `OfflineGameState` | `ApiConst.OFFLINE_GAME_STATE` |  | statycznie |
| `OpenEulaScreen` | `ApiConst.OPEN_EULA_SCREEN` |  | statycznie |
| `OpenInstallationScreen` | `ApiConst.OPEN_INSTALLATION_SCREEN` | `{GameReleaseKey: tekst}` | nagrane |
| `OwnedGameReleaseKeys` | `ApiConst.OWNED_GAME_RELEASE_KEYS` |  | statycznie |
| `PlatformLoginConflict` | `ApiConst.PLATFORM_LOGIN_CONFLICT` |  | statycznie |
| `PluginsDetails` | `ApiConst.PLUGINS_DETAILS` |  | statycznie |
| `PrivateChannelPasswordStatus` | `ApiConst.PRIVATE_CHANNEL_PASSWORD_STATUS` |  | statycznie |
| `ProductDetailsUpdate` | `ApiConst.PRODUCT_DETAILS_UPDATE` | `{Values: [{changelog, content_system_compatibility, dlcs, downloads, expanded_dlcs, game_type, id, images…}]}` | nagrane |
| `PusherConnected` | `ApiConst.PUSHER_CONNECTED` | `{}` (z kodu obsługi) | statycznie |
| `PusherDisconnected` | `ApiConst.PUSHER_DISCONNECTED` | `{}` (z kodu obsługi) | statycznie |
| `RemoteConfigChanged` | `ApiConst.REMOTE_CONFIG_CHANGED` | `{}` (z kodu obsługi) | statycznie |
| `ScanAndImportStateChange` | `ApiConst.SCAN_IMPORT_STATE_CHANGE` | `{}` (z kodu obsługi) | statycznie |
| `SetInternetConnectivityState` | `ApiConst.SET_INTERNET_CONNECTIVITY_STATE` |  | statycznie |
| `SetOnlineState` | `ApiConst.SET_ONLINE_STATE` |  | statycznie |
| `SetSettingsData` | `ApiConst.SET_SETTINGS_DATA` | `{}` (z kodu obsługi) | statycznie |
| `SetTrayState` | `ApiConst.SET_TRAY_STATE` |  | statycznie |
| `SetUserInfo` | `ApiConst.SET_USER_INFO` | `{}` (z kodu obsługi) | statycznie |
| `SetWindowMaximizedState` | `ApiConst.SET_WINDOW_MAXIMIZED_STATE` | `{}` (z kodu obsługi) | statycznie |
| `ShowDownloads` | `ApiConst.SHOW_DOWNLOADS` | `{}` (z kodu obsługi) | statycznie |
| `ShowFriendsWindow` | `ApiConst.SHOW_FRIENDS_WINDOW` | `{}` (z kodu obsługi) | statycznie |
| `ShowGameView` | `ApiConst.SHOW_GAME_VIEW` |  | statycznie |
| `ShowLibrary` | `ApiConst.SHOW_LIBRARY` | `{}` (z kodu obsługi) | statycznie |
| `ShowMessagesWindow` | `ApiConst.SHOW_MESSAGES_WINDOW` | `{}` (z kodu obsługi) | statycznie |
| `ShowOfflinePage` | `ApiConst.SHOW_OFFLINE_PAGE` | `{}` (z kodu obsługi) | statycznie |
| `ShowRedeemPage` | `ApiConst.SHOW_REDEEM_PAGE` | `{}` (z kodu obsługi) | statycznie |
| `ShowSettingsWindow` | `ApiConst.SHOW_SETTINGS_WINDOW` | `{}` (z kodu obsługi) | statycznie |
| `ShowStore` | `ApiConst.SHOW_STORE` | `{}` (z kodu obsługi) | statycznie |
| `ShowStoreUrl` | `ApiConst.SHOW_STORE_URL` |  | statycznie |
| `SleepEvent` | `ApiConst.SLEEP_EVENT` |  | statycznie |
| `SubscribedGameReleaseKeys` | `ApiConst.SUBSCRIBED_GAME_RELEASE_KEYS` |  | statycznie |
| `ToggleSearch` | `ApiConst.TOGGLE_POWER_SEARCH` | `{}` (z kodu obsługi) | statycznie |
| `UpdatedPresenceStatus` | `ApiConst.UPDATED_PRESENCE_STATUS` |  | statycznie |
| `WindowFocusStateChanged` | `ApiConst.SET_FOCUS_STATE` |  | statycznie |
| `WindowHeaderPressed` | `ApiConst.WINDOW_HEADER_PRESSED` | `{}` (z kodu obsługi) | statycznie |

## Front → natywny (58)

| Polecenie | Klucz w EventsConst | Argumenty | Status |
|---|---|---|---|
| `AbortAddOfflineGame` | `abortImport` | nie wywoływane w client.js | statycznie |
| `AbortCurrentTask` | `abortCurrentTask` | `{GameReleaseKey}` | statycznie |
| `AddOfflineGame` | `import` | bez argumentów | statycznie |
| `AddToLibrary` | `addToLibrary` | nie wywoływane w client.js | statycznie |
| `BrowseDefaultInstallPathSetting` | `browseDefaultInstallPathSetting` | nie wywoływane w client.js | statycznie |
| `BrowseExtrasPathSetting` | `browseExtrasPathSetting` | nie wywoływane w client.js | statycznie |
| `BrowseTemporaryUpdatePathSetting` | `browseTemporaryUpdatePathSetting` | nie wywoływane w client.js | statycznie |
| `ChatOpenRoom` | `openRoom` | nie wywoływane w client.js | statycznie |
| `CheckForGalaxyUpdate` | `checkForGalaxyUpdate` | bez argumentów | statycznie |
| `CheckForUpdates` | `checkForUpdates` | `{Force, GameReleaseKey}` | statycznie |
| `CloudSyncAbort` | `cloudSyncAbort` | `{GameReleaseKey}` | statycznie |
| `CloudSyncQuotaExceededResponseOnStopPlaying` | `resolveCloudSyncQuotaExceededStartOrStopPlaying` | `{gameId, response}` | statycznie |
| `CloudSyncQuotaExceededResponseOnUninstall` | `resolveCloudSyncQuotaExceededUninstall` | `{gameId, response}` | statycznie |
| `ConnectToGOG` | `connect` | bez argumentów | statycznie |
| `ContinueOffline` | `continueOffline` | nie wywoływane w client.js | statycznie |
| `DownloadCloudSaves` | `downloadCloudSaves` | `{GameReleaseKey}` | statycznie |
| `DownloadGoodies` | `downloadGoodies` | `{GameReleaseKey, Goodies}` | statycznie |
| `DownloadsListClear` | `clear` | bez argumentów | statycznie |
| `DownloadsListJobDeleted` | `remove` | `{JobId}` | statycznie |
| `DownloadsListJobItemOpened` | `openFile` | `{JobId}` | statycznie |
| `DownloadsListOrderChanged` | `reordered` | `{JobsIds}` | statycznie |
| `DownloadsListPauseAll` | `pauseAll` | bez argumentów | statycznie |
| `DownloadsListResumeAll` | `resumeAll` | bez argumentów | statycznie |
| `ExitGalaxyClient` | `exit` | bez argumentów | statycznie |
| `ExternalChatMessageRequest` | `externalChatMessageRequest` | `{content, platform, recipient_user_id}` | statycznie |
| `FetchInstallationData` | `fetch` | `{BuildId, GameReleaseKey}` | statycznie |
| `FocusMainWindow` | `focusMain` | `{makeTopMost}` | statycznie |
| `FocusWindow` | `focus` | `{windowName, windowNameToFocus}` | statycznie |
| `ImportFolder` | `importFolder` | `{gameReleaseKey, gameTitle}` | statycznie |
| `InstallFreeToPlay` | `installFreeToPlay` | `{AuthMetod, GameReleaseKey}` | statycznie |
| `InstallGame` | `install` | `{GameReleaseKey, GameTitle, RelatedProducts, SelectedLanguage, SelectedPath, Optionals: {DesktopShortcut, DownloadGoodies, DisableAutoUpdating}, SelectedBuildId, SelectedDlcs?}` | statycznie |
| `InstallGameBrowsePath` | `browsePath` | `{GameReleaseKey}` | statycznie |
| `JoinMultiplayerMatch` | `join` | `{ClientId, ConnectionString, InviteSenderId, ProductId}` | statycznie |
| `LinkExecutable` | `linkExecutable` | nie wywoływane w client.js | statycznie |
| `LoadExternalUrl` | `externalUrl` | nie wywoływane w client.js | statycznie |
| `LoadPageError` | `loadError` | nie wywoływane w client.js | statycznie |
| `LoginPopupClosed` | `popupClosed` | nie wywoływane w client.js | statycznie |
| `LoginSuccess` | `success` | nie wywoływane w client.js | statycznie |
| `LogoutUser` | `logout` | bez argumentów | statycznie |
| `MoreOptionCommon` | `common` | nie wywoływane w client.js | statycznie |
| `MoreOptionOther` | `other` | nie wywoływane w client.js | statycznie |
| `OpenWindow` | `open` | nie wywoływane w client.js | statycznie |
| `RedeemFlowCanceled` | `canceled` | bez argumentów | statycznie |
| `RedeemFlowSucceed` | `succeed` | `{gameId}` | statycznie |
| `RemoveExecutables` | `removeExecutables` | `{gameReleaseKey}` | statycznie |
| `RemoveFromLibrary` | `removeFromLibrary` | `{gameReleaseKey}` | statycznie |
| `ResolveCloudSyncConflict` | `resolveCloudSyncConflict` | `{gameId, resolveWith}` | statycznie |
| `RetryCloudSync` | `retryCloudSync` | `{GameReleaseKey}` | statycznie |
| `RetryFailedTask` | `retryFailedTask` | `{GameReleaseKey}` | statycznie |
| `SelectExecutable` | `selectExecutable` | `{gameReleaseKey, playTaskId}` | statycznie |
| `SelfUpdateResponse` | `selfUpdateResponse` | `{updateNow}` | statycznie |
| `SetPresenceStatus` | `setPresenceStatus` | `{presence}` | statycznie |
| `ShowFolder` | `showFolder` | `{folderType, gameReleaseKey}` | statycznie |
| `SidebarStateChanged` | `sidebarStateChanged` | nie wywoływane w client.js | statycznie |
| `StartGameUpdate` | `startGameUpdate` | `{GameReleaseKey}` | statycznie |
| `UpdateNotifications` | `menuNotificationsCountChange` | nie wywoływane w client.js | statycznie |
| `UpdateSetting` | `updateSetting` | `{key, value}` | statycznie |
| `Verify` | `verify` | `{GameReleaseKey}` | nagrane |

## Inne nazwy widziane w client.js (do przypisania)

GetGamesData, SubscribeTopicRequest/Response (pusher), UploadInProgress, UrlLoadRetryRequest, CefUrlLoadStatus, TotalJobProgress, RecentlyPlayedReleasesChanged, InstalledGameUpdated, GameCloudStorageSyncedFailed, FriendsOnlineChanged, StartGameUpdate
