# Komunikacja procesów GOG Galaxy 2.1.13.83 (R4)

Źródła: nazwy typów protobuf z binariów (`strings`), logi `GalaxyClientService.log` / `GalaxyClient.log` laboratorium,
front nakładki `web/overlay.js`, własna usługa SDK OpenGalaxy (`og-core/src/sdk.rs`, działa z grami) oraz – przy murze
(Galaxy używa protobuf-lite, bez wkompilowanych deskryptorów pól) – pliki `.proto` projektu Comet (irori,
`crates/comet/proto/`, Apache-2.0), które tu tylko przywołujemy, nie kopiujemy.

## Procesy

| Proces | Rola | Kanał |
|---|---|---|
| `GalaxyClient.exe` | klient (Qt + Chromium), front w `web/` | most JS ↔ natywny (`analysis/most/`) |
| `GalaxyClientService.exe` | usługa Windows z uprawnieniami administratora | TCP `127.0.0.1:9978` |
| `GalaxyCommunication.exe` | usługa dla gier (SDK `Galaxy.dll`/`Galaxy64.dll`) | TCP `127.0.0.1:9977`, potok `\\.\pipe\Galaxy-%u-CommunicationService-Overlay` |
| `GalaxyOverlay.exe` | nakładka w grze (CEF, front `web/overlay.html`) | potoki `…-CommunicationService-Overlay`, `\\.\pipe\Galaxy-%u-Overlay-Game` |
| `overlay_injector_*.exe` + `overlay_mediator_*.dll` | wstrzyknięcie nakładki do procesu gry (DirectX); dla Vulkana warstwa `galaxy_overlay_vklayer_*.json` | – |

`%u` = PID procesu gry.

## Ramka (wspólna dla wszystkich kanałów)

```
[u16 big-endian: długość nagłówka][gog.protocols.pb.Header][treść protobuf]
Header { sort (podprotokół), type (typ wiadomości), size (długość treści), oseq (numer sekwencji),
         rozszerzenia odpowiedzi: rseq = 100, code = 101 (200/400/401/403/404/409/500…), description = 102 }
```

Potwierdzone: usługa SDK OpenGalaxy mówi tym formatem z prawdziwymi grami (port 9977). Log `GalaxyClientService`
pokazuje te same pola („Sending response of type N [Sequence Number: …], rseq …, size …”).

Podprotokoły (`sort`): 1 = `communication_service` (gra ↔ usługa), 3 = `overlay_for_service`, 6 = `overlay_for_peer`,
7 = `overlay_for_client`.

## Klient ↔ GalaxyClientService (`galaxy.protocols.client_service`, TCP 9978)

Usługa uruchamiana na żądanie („Starting service 'GalaxyClientService' asynchronously”), kończy się po bezczynności.
Uwierzytelnienie bez tokenu: usługa ustala PID nadawcy z gniazda, ścieżkę jego pliku i wpuszcza tylko zaufany
`C:\Program Files\GOG Galaxy\GalaxyClient.exe` („The sender was recognized as a trusted client (GalaxyClient)”).

Typy z binariów i logu; numer = typ odpowiedzi z logu (żądanie zwykle numer niżej):

| Żądanie | Odpowiedź (typ) | Do czego |
|---|---|---|
| `LaunchElevatedRequest` | `LaunchElevatedResponse` (2) | uruchomienie instalatora/skryptu z uprawnieniami |
| `FixDirectoryPrivilegesRequest` | (4) | prawa do katalogów (`webcache`, gry) |
| `QueryProcessesInfoRequest` | `QueryProcessesInfoResponse` (8), `ProcessInfo` | czy gra działa (najczęstsze, co kilka sekund) |
| `MoveAndVerifyGlobalDependencyRequest` | (14) | przeniesienie i sprawdzenie zależności globalnych (redystrybucje) |
| `CreateVulkanRegistryKeysRequest` | (20) | rejestracja warstwy Vulkan nakładki w HKLM |
| `WaitForExitRequest` | `WaitForExitResponse` (22) | czekanie na koniec procesu gry |
| `SetUpGalaxyFilesAndDirectoriesRequest` | (24) | przygotowanie katalogów Galaxy |
| `DeleteStaleLockFilesRequest` / `DeleteLockFilesRequest` | (30) | sprzątanie plików blokad po awarii |
| `RemoveCompatibilityFlagsRequest` | `RemoveCompatibilityFlagsResponse` (32) | usunięcie flag zgodności Windows z plików Galaxy |
| `KillProcessRequest` | `KillProcessResponse` | zatrzymanie gry |
| `CreateDirectoryRequest`, `DeleteServiceRequest` | `DeleteServiceResponse` | katalog z uprawnieniami, wyrejestrowanie usługi |

**Wniosek dla OpenGalaxy:** ta usługa istnieje tylko po to, by zwykły klient Windows mógł wykonać operacje
administratora. Na Linuksie gry instalujemy w katalogach użytkownika, procesy śledzimy sami (`/proc`, pid z
`std::process::Child`), zależności rozpakowujemy bez podnoszenia uprawnień – odpowiednik nie jest potrzebny.

## Gra ↔ GalaxyCommunication (`communication_service`, sort 1, TCP 9977)

Opisane i zaimplementowane w `og-core/src/sdk.rs` (logowanie gry, osiągnięcia, statystyki, tabele wyników, czas gry,
zapisy w chmurze). Typy związane z nakładką: `StartOverlaySessionRequest` (gra prosi o nakładkę),
`OverlayStateChangeNotification` (nakładka otwarta/zamknięta – gra pauzuje), `GameJoinRequestNotification`.

## Nakładka

Przebieg (z nazw typów, potoków i frontu):

1. Gra z SDK łączy się z usługą (9977) i wysyła `StartOverlaySessionRequest`.
2. Usługa uruchamia `GalaxyOverlay.exe`, a ten `overlay_injector`, który wstrzykuje `overlay_mediator` do gry
   (hak na Present w DirectX) albo używa warstwy Vulkan.
3. `overlay_for_service` (sort 3, potok `Galaxy-%u-CommunicationService-Overlay`): nakładka pobiera token
   (`ACCESS_TOKEN_REQUEST/RESPONSE`), dostaje `NOTIFY_ACHIEVEMENT_UNLOCKED` (powiadomienie o osiągnięciu),
   `SHUTDOWN`, zgłasza `OVERLAY_INITIALIZATION_NOTIFICATION`.
4. `overlay_for_peer` (sort 6, potok `Galaxy-%u-Overlay-Game`): stan i widoczność nakładki dla gry, okno zaproszeń,
   prośba o dołączenie, otwarcie strony WWW, wyłączenie wyskakujących okien.
5. `overlay_for_client` (sort 7): klient ↔ nakładka – `OverlayFrontendInitData`, `OverlayToClient*`,
   `ClientToOverlay*`; treść to `process_id` + JSON w polu `data`.
6. Front nakładki (`overlay.js`) dostaje JSON przez `window.galaxyOverlay` (`initialize`, `screenshotTaken`,
   `dataFromClient`, `pusherMessage`, `suppressNotifications`, `achievement.add`, `hide`) i rozsyła polecenia
   `Initialize`, `ScreenshotStarted/Taken/Failed`, `SuppressNotifications`, `AddAchievement`, `HideAllViews`,
   `ShowViewMain`, `ShowViewInviteToGame`, `ShowViewExternalWebsite`, `DataFromClient`, `PusherMessage`,
   `CefUrlLoadStatus`, `UrlLoadRetryRequest`; do natywnej strony wysyła (`sendToOverlay`) `SetState`,
   `GameInviteSent`, `gameJoinRequest`.

**Wniosek dla OpenGalaxy:** nakładka w grze to wstrzykiwanie kodu do procesów Windows (pod Wine/Proton: hak DirectX
w DXVK albo warstwa Vulkan). To najbardziej ryzykowna część Galaxy, a gry działają bez niej (SDK nie wymaga nakładki;
OpenGalaxy nie odpowiada na `StartOverlaySessionRequest` i gry startują normalnie). Zamiast powiadomienia z nakładki
`og graj` pokazuje odblokowane osiągnięcie jako powiadomienie pulpitu (freedesktop Notifications: `notify-send`,
a bez niego `gdbus`). Prawdziwa nakładka (warstwa Vulkan) dopiero, jeśli użytkownicy jej zechcą.
