# Katalog poleceń mostu `legacy` (GOG Galaxy 2.1.13.83)

Źródło: statycznie z `web/client.js` (`ApiConst.*`, `EventsConst.external.client`). Format wiadomości:
`{"Command": "<Nazwa>", "Arguments": {...}}`. Front → natywny: `window.sendToClient(json)`;
natywny → front: sygnał `legacy.nativeCommandReceived(json)`.

Kolumna *Argumenty* uzupełniana z nagrań (`lab/mcp/siec/most-*.jsonl`).

## Natywny → front (71)

| Polecenie | Stała w client.js | Argumenty | Status |
|---|---|---|---|
| `ActivityFeed` | `ApiConst.ACTIVITY_FEED` | | statycznie |
| `BrowserDestroyed` | `ApiConst.BROWSER_DESTOYED` | | statycznie |
| `BuildPreviewData` | `ApiConst.BUILD_PREVIEW_DATA` | | statycznie |
| `BuildsListPreviewData` | `ApiConst.BUILDS_LIST_PREVIEW_DATA` | | statycznie |
| `CampaignParamsForLogin` | `ApiConst.CAMPAIGN_PARAMS_FOR_LOGIN` | | statycznie |
| `ChatOpenRoom` | `ApiConst.CHAT_OPEN_ROOM` | | statycznie |
| `CloudSyncConflict` | `ApiConst.CLOUD_SYNC_CONFLICT` | | statycznie |
| `CloudSyncFinished` | `ApiConst.CLOUD_SYNC_FINISHED` | | statycznie |
| `CloudSyncQuotaExceededOnStartPlaying` | `ApiConst.CLOUD_SYNC_QUOTA_EXCEEDED_ON_PLAY_START` | | statycznie |
| `CloudSyncQuotaExceededOnStopPlaying` | `ApiConst.CLOUD_SYNC_QUOTA_EXCEEDED_ON_PLAY_STOP` | | statycznie |
| `CloudSyncQuotaExceededOnUninstall` | `ApiConst.CLOUD_SYNC_QUOTA_EXCEEDED_ON_UNINSTALL` | | statycznie |
| `CloudSyncUpdate` | `ApiConst.CLOUD_SYNC_UPDATE` | | statycznie |
| `DesktopNotificationResponse` | `ApiConst.DESKTOP_NOTIFICATION_RESPONSE` | | statycznie |
| `DisplayInteractiveNotification` | `ApiConst.DISPLAY_INTERACTIVE_NOTIFICATION` | | statycznie |
| `DisplaySimpleNotification` | `ApiConst.DISPLAY_SIMPLE_NOTIFICATION` | | statycznie |
| `EditTagsFailed` | `ApiConst.EDIT_TAGS_FAILED` | | statycznie |
| `EditTagsSucceeded` | `ApiConst.EDIT_TAGS_SUCCEEDED` | | statycznie |
| `EulaResponse` | `ApiConst.EULA_RESPONSE` | | statycznie |
| `ExecutableSelected` | `ApiConst.EXECUTABLE_SELECTED` | | statycznie |
| `ExternalAccounts` | `ApiConst.EXTERNAL_ACCOUNTS` | | statycznie |
| `FetchInstallationData` | `ApiConst.FETCH_INSTALLATION_DATA` | | statycznie |
| `FrameLoadEvent` | `ApiConst.FRAME_LOAD_EVENT` | | statycznie |
| `FriendsRecentPlaySessionsData` | `ApiConst.FRIENDS_RECENT_PLAY_SESSIONS_DATA` | | statycznie |
| `FrontendRequestFailed` | `ApiConst.FRONTEND_REQUEST_FAILED` | | statycznie |
| `GalaxyUpdateStateChange` | `ApiConst.GALAXY_UPDATE_STATE_CHANGE` | | statycznie |
| `GameLayoutCommand` | `ApiConst.GAME_LAYOUT_COMMAND` | | statycznie |
| `GamePlayingState` | `ApiConst.GAME_PLAYING_STATE` | | statycznie |
| `GameSessionFinished` | `ApiConst.GAME_SESSION_FINISHED` | | statycznie |
| `GameUpdateStateChange` | `ApiConst.GAME_UPDATE_STATE_CHANGE` | | statycznie |
| `GamesDataById` | `ApiConst.GAMES_DATA_BY_ID` | | statycznie |
| `GamesDataForQuery` | `ApiConst.GAMES_DATA_FOR_QUERY` | | statycznie |
| `GamesPiecesData` | `ApiConst.GAMES_PIECES_DATA` | | statycznie |
| `HistogramData` | `ApiConst.HISTOGRAM_DATA` | | statycznie |
| `Initialize` | `ApiConst.INITIALIZE` | | statycznie |
| `InstalledGameReleaseKeys` | `ApiConst.INSTALLED_GAME_RELEASE_KEYS` | | statycznie |
| `JobQueueStateChanged` | `ApiConst.JOB_STATE_CHANGED` | | statycznie |
| `NativeUpdateButtonClicked` | `ApiConst.NATIVE_UPDATE_BUTTON_CLICKED` | | statycznie |
| `OfflineGameState` | `ApiConst.OFFLINE_GAME_STATE` | | statycznie |
| `OpenEulaScreen` | `ApiConst.OPEN_EULA_SCREEN` | | statycznie |
| `OpenInstallationScreen` | `ApiConst.OPEN_INSTALLATION_SCREEN` | | statycznie |
| `OwnedGameReleaseKeys` | `ApiConst.OWNED_GAME_RELEASE_KEYS` | | statycznie |
| `PlatformLoginConflict` | `ApiConst.PLATFORM_LOGIN_CONFLICT` | | statycznie |
| `PluginsDetails` | `ApiConst.PLUGINS_DETAILS` | | statycznie |
| `PrivateChannelPasswordStatus` | `ApiConst.PRIVATE_CHANNEL_PASSWORD_STATUS` | | statycznie |
| `ProductDetailsUpdate` | `ApiConst.PRODUCT_DETAILS_UPDATE` | | statycznie |
| `PusherConnected` | `ApiConst.PUSHER_CONNECTED` | | statycznie |
| `PusherDisconnected` | `ApiConst.PUSHER_DISCONNECTED` | | statycznie |
| `RemoteConfigChanged` | `ApiConst.REMOTE_CONFIG_CHANGED` | | statycznie |
| `ScanAndImportStateChange` | `ApiConst.SCAN_IMPORT_STATE_CHANGE` | | statycznie |
| `SetInternetConnectivityState` | `ApiConst.SET_INTERNET_CONNECTIVITY_STATE` | | statycznie |
| `SetOnlineState` | `ApiConst.SET_ONLINE_STATE` | | statycznie |
| `SetSettingsData` | `ApiConst.SET_SETTINGS_DATA` | | statycznie |
| `SetTrayState` | `ApiConst.SET_TRAY_STATE` | | statycznie |
| `SetUserInfo` | `ApiConst.SET_USER_INFO` | | statycznie |
| `SetWindowMaximizedState` | `ApiConst.SET_WINDOW_MAXIMIZED_STATE` | | statycznie |
| `ShowDownloads` | `ApiConst.SHOW_DOWNLOADS` | | statycznie |
| `ShowFriendsWindow` | `ApiConst.SHOW_FRIENDS_WINDOW` | | statycznie |
| `ShowGameView` | `ApiConst.SHOW_GAME_VIEW` | | statycznie |
| `ShowLibrary` | `ApiConst.SHOW_LIBRARY` | | statycznie |
| `ShowMessagesWindow` | `ApiConst.SHOW_MESSAGES_WINDOW` | | statycznie |
| `ShowOfflinePage` | `ApiConst.SHOW_OFFLINE_PAGE` | | statycznie |
| `ShowRedeemPage` | `ApiConst.SHOW_REDEEM_PAGE` | | statycznie |
| `ShowSettingsWindow` | `ApiConst.SHOW_SETTINGS_WINDOW` | | statycznie |
| `ShowStore` | `ApiConst.SHOW_STORE` | | statycznie |
| `ShowStoreUrl` | `ApiConst.SHOW_STORE_URL` | | statycznie |
| `SleepEvent` | `ApiConst.SLEEP_EVENT` | | statycznie |
| `SubscribedGameReleaseKeys` | `ApiConst.SUBSCRIBED_GAME_RELEASE_KEYS` | | statycznie |
| `ToggleSearch` | `ApiConst.TOGGLE_POWER_SEARCH` | | statycznie |
| `UpdatedPresenceStatus` | `ApiConst.UPDATED_PRESENCE_STATUS` | | statycznie |
| `WindowFocusStateChanged` | `ApiConst.SET_FOCUS_STATE` | | statycznie |
| `WindowHeaderPressed` | `ApiConst.WINDOW_HEADER_PRESSED` | | statycznie |

## Front → natywny (58)

| Polecenie | Klucz w EventsConst | Argumenty | Status |
|---|---|---|---|
| `AbortAddOfflineGame` | `abortImport` | | statycznie |
| `AbortCurrentTask` | `abortCurrentTask` | | statycznie |
| `AddOfflineGame` | `import` | | statycznie |
| `AddToLibrary` | `addToLibrary` | | statycznie |
| `BrowseDefaultInstallPathSetting` | `browseDefaultInstallPathSetting` | | statycznie |
| `BrowseExtrasPathSetting` | `browseExtrasPathSetting` | | statycznie |
| `BrowseTemporaryUpdatePathSetting` | `browseTemporaryUpdatePathSetting` | | statycznie |
| `ChatOpenRoom` | `openRoom` | | statycznie |
| `CheckForGalaxyUpdate` | `checkForGalaxyUpdate` | | statycznie |
| `CheckForUpdates` | `checkForUpdates` | | statycznie |
| `CloudSyncAbort` | `cloudSyncAbort` | | statycznie |
| `CloudSyncQuotaExceededResponseOnStopPlaying` | `resolveCloudSyncQuotaExceededStartOrStopPlaying` | | statycznie |
| `CloudSyncQuotaExceededResponseOnUninstall` | `resolveCloudSyncQuotaExceededUninstall` | | statycznie |
| `ConnectToGOG` | `connect` | | statycznie |
| `ContinueOffline` | `continueOffline` | | statycznie |
| `DownloadCloudSaves` | `downloadCloudSaves` | | statycznie |
| `DownloadGoodies` | `downloadGoodies` | | statycznie |
| `DownloadsListClear` | `clear` | | statycznie |
| `DownloadsListJobDeleted` | `remove` | | statycznie |
| `DownloadsListJobItemOpened` | `openFile` | | statycznie |
| `DownloadsListOrderChanged` | `reordered` | | statycznie |
| `DownloadsListPauseAll` | `pauseAll` | | statycznie |
| `DownloadsListResumeAll` | `resumeAll` | | statycznie |
| `ExitGalaxyClient` | `exit` | | statycznie |
| `ExternalChatMessageRequest` | `externalChatMessageRequest` | | statycznie |
| `FetchInstallationData` | `fetch` | | statycznie |
| `FocusMainWindow` | `focusMain` | | statycznie |
| `FocusWindow` | `focus` | | statycznie |
| `ImportFolder` | `importFolder` | | statycznie |
| `InstallFreeToPlay` | `installFreeToPlay` | | statycznie |
| `InstallGame` | `install` | | statycznie |
| `InstallGameBrowsePath` | `browsePath` | | statycznie |
| `JoinMultiplayerMatch` | `join` | | statycznie |
| `LinkExecutable` | `linkExecutable` | | statycznie |
| `LoadExternalUrl` | `externalUrl` | | statycznie |
| `LoadPageError` | `loadError` | | statycznie |
| `LoginPopupClosed` | `popupClosed` | | statycznie |
| `LoginSuccess` | `success` | | statycznie |
| `LogoutUser` | `logout` | | statycznie |
| `MoreOptionCommon` | `common` | | statycznie |
| `MoreOptionOther` | `other` | | statycznie |
| `OpenWindow` | `open` | | statycznie |
| `RedeemFlowCanceled` | `canceled` | | statycznie |
| `RedeemFlowSucceed` | `succeed` | | statycznie |
| `RemoveExecutables` | `removeExecutables` | | statycznie |
| `RemoveFromLibrary` | `removeFromLibrary` | | statycznie |
| `ResolveCloudSyncConflict` | `resolveCloudSyncConflict` | | statycznie |
| `RetryCloudSync` | `retryCloudSync` | | statycznie |
| `RetryFailedTask` | `retryFailedTask` | | statycznie |
| `SelectExecutable` | `selectExecutable` | | statycznie |
| `SelfUpdateResponse` | `selfUpdateResponse` | | statycznie |
| `SetPresenceStatus` | `setPresenceStatus` | | statycznie |
| `ShowFolder` | `showFolder` | | statycznie |
| `SidebarStateChanged` | `sidebarStateChanged` | | statycznie |
| `StartGameUpdate` | `startGameUpdate` | | statycznie |
| `UpdateNotifications` | `menuNotificationsCountChange` | | statycznie |
| `UpdateSetting` | `updateSetting` | | statycznie |
| `Verify` | `verify` | `{GameReleaseKey}` | nagrane |

## Inne nazwy widziane w client.js (do przypisania)

GetGamesData, SubscribeTopicRequest/Response (pusher), UploadInProgress, UrlLoadRetryRequest, CefUrlLoadStatus, TotalJobProgress, RecentlyPlayedReleasesChanged, InstalledGameUpdated, GameCloudStorageSyncedFailed, FriendsOnlineChanged, StartGameUpdate
