<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo-en.png">
    <img alt="OpenGalaxy – GOG Client for Linux" src="docs/logo-en-jasne-tlo.png" width="520">
  </picture>
</p>

# OpenGalaxy

A native Linux client for GOG, rebuilt from a clean-room analysis of GOG Galaxy 2.1 — no Wine for the client itself, no telemetry.

> **OpenGalaxy is an unofficial, community-made client.** It is not affiliated with, endorsed by or supported by
> GOG sp. z o.o., the GOG store or CD PROJEKT. "GOG" and "GOG Galaxy" are trademarks of their respective owners.
> You need your own GOG account; OpenGalaxy only gives you access to games you own, and purchases are always made on gog.com.

Polish version: [README.pl.md](README.pl.md).

## Screenshots

<table>
  <tr>
    <td><img src="docs/screenshots/login.png" alt="Sign-in screen"></td>
    <td><img src="docs/screenshots/store.png" alt="GOG store"></td>
  </tr>
  <tr>
    <td align="center">Sign-in screen</td>
    <td align="center">GOG store</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/store-details.png" alt="Store with product details"></td>
    <td><img src="docs/screenshots/settings.png" alt="Settings"></td>
  </tr>
  <tr>
    <td align="center">Product details</td>
    <td align="center">Settings</td>
  </tr>
</table>

## Download

Get the latest build from [Releases](https://github.com/homoklikus/OpenGalaxy/releases):

- **AppImage (portable)** – `chmod +x OpenGalaxy-x86_64.AppImage` and run it. The command-line tool is inside too:
  `./OpenGalaxy-x86_64.AppImage og --help`. Everything the AppImage writes stays in the folder it lives in:
  `config/`, `cache/`, `data/` (Wine prefixes), `Games/` (default install folder) and `Installers/`, so keep it
  in a folder of its own. It only adds itself to the application menu when started with `--integracja`.
- **tar.gz** – the `opengalaxy` and `og` programs for a regular installation using the usual XDG folders.
  An empty file named `portable` next to them switches to the same portable layout.

Requires glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and later) and fontconfig; Windows games need
Wine or Proton.

## Features

- **Account**: sign in on GOG's own login page (OpenGalaxy never sees your password), token refresh, offline mode.
- **Library**: every owned game (GOG and connected platforms) with covers, hidden games, playtime and last played date.
- **Install**: choose the version per game — Linux (offline MojoSetup installer, unpacked without running the script),
  Windows or macOS (content-system v2, byte-identical to GOG Galaxy installs); updates download only changed files and
  use GOG's binary patches (xdelta3) where available, like GOG Galaxy; file verification and repair; uninstall that
  keeps your saves; older builds on request.
- **Play**: Lutris-style runners — system Wine, Lutris runners, Steam/Flatpak Proton, GE-Proton (default), umu;
  one prefix per game; gamemode and MangoHud; DOS games through system DOSBox with GOG's configs.
- **Playtime** reported to GOG exactly like GOG Galaxy (whole minutes per session, queued when offline).
- **Cloud saves**: two-way sync compatible with GOG Galaxy, before and after playing; never deletes anything,
  conflicts keep both files.
- **Achievements, stats and leaderboards**: a built-in replacement of the Galaxy communication service (port 9977) so
  games using the GOG Galaxy SDK work under Wine/Proton; the game page shows each leaderboard's top players and your rank.
- **Friends**: online status, what they play, live notifications (GOG notification pusher).
- **Downloads**: one queue for installs, updates and verification with pause, cancel and reordering; speed limit with an
  optional hour window (e.g. only 22:00–08:00); automatic game updates (opt-in); official offline installers
  (`setup_*.exe` + `.bin`, `.sh`, `.pkg`) downloaded with MD5 verification.
- **Installer backup**: a tab that keeps the offline installers of every game you own on your own disk (e.g. an
  external drive) – Windows, Linux and/or macOS, in your language, with owned DLC and extras (manuals, soundtracks).
  It shows which backups are missing or outdated, backs up the whole library in one queue, replaces older installer
  versions only after the new ones are verified, and can re-check every file against GOG's MD5 checksums. The backup
  is for your own use: installers remain protected by copyright and GOG's user agreement, so please don't share them.
- **Store**: GOG catalogue with prices in your currency, sales, bestsellers, new releases, genre filters and search;
  owned games are marked, wishlist can be edited; purchases are finished on gog.com in the browser.
- **Chat** with friends: conversations, sending messages, unread counters, live updates.
- **Interface**: library with featured games, genre filters, grid and list views and a game panel; game pages with
  screenshots, DLC and changelog; downloads, friends and settings pages; system tray; Polish and English.
- **Privacy**: no telemetry at all; presence ("playing …") is off by default; playtime, cloud saves and the SDK service can be
  switched off. The SDK service (port 9977) runs only while a game started by OpenGalaxy is running, answers only
  programs of the same user and hands a game token only to that game.

## Usage

Requirements: Rust (stable), a Linux desktop. Optional: Wine or Proton (Windows games), DOSBox (Linux DOS releases).

```sh
./opengalaxy                  # graphical client (Slint); builds on first run
./og                          # command line: status and list of commands
./og login                    # sign in through the browser
./og biblioteka               # library
./og systemy <game>           # available versions (linux / windows / osx)
./og zainstaluj <game> --system linux|windows|osx
./og instalator <game> --system windows   # official offline installer, MD5-verified
./og graj <game>              # play; --runner, --gamemode, --mangohud
./og aktualizacje / aktualizuj / sprawdz / odinstaluj
./og chmura <game>            # cloud saves
./og osiagniecia <game>       # achievements
./og znajomi / powiadomienia / nasluchuj
./og czat [<friend> [--wyslij "…"]]
./og sklep [<phrase>] [--promocje]
./og prywatnosc               # privacy settings
./og wyniki <game> [--tablica <key>]  # game leaderboards: top entries and your rank
./og kopia                    # backup status of every game; --wszystkie backs up the whole library
./og kopia <game> --weryfikuj # check a game's backup files (size and MD5)
./og limit 5 --godziny 22-8   # speed limit (MB/s), optionally only in an hour window
./og aktualizacje --auto tak  # automatic game updates in the graphical client
```

Games can be given by product id, `gog_` key or part of the title. Data lives in `~/.config/opengalaxy`
(tokens, mode 0600), `~/.local/share/opengalaxy` (prefixes, sessions) and `~/.cache/opengalaxy`.
The graphical client is available in Polish and English (Settings → Language; by default it follows the system language).
The `og` command names and messages are in Polish for now.
On first start the client installs its icon and an application menu entry in your user profile
(`opengalaxy --integracja` does only that).

## Repository layout

| Path | Contents |
|---|---|
| `crates/og-core` | core library: account, library, install/update, launching, cloud saves, SDK service, notifications |
| `crates/og-cli` | `og` command line tool |
| `crates/og-ui` | `opengalaxy` graphical client (Slint) |
| `analysis/` | protocol and API notes from the analysis of GOG Galaxy (Polish), decoding tools |
| `lab/` | test lab: the original client under Wine, MCP test server, Frida scripts (recordings are never committed) |
| `proto/gog_protocols` | GOG Galaxy protobuf definitions by Yepoleb (CC0), used where the binaries carry no descriptors |
| `tools/galaxy-service` | tiny Windows service stub the GOG SDK expects inside a game's prefix |

## How it was made

GOG Galaxy 2.1.13.83 was run in a Wine lab and observed: its web front end over the Chrome DevTools protocol, its native
TLS traffic through Frida hooks, the SDK channel on port 9977, its local databases. Every OpenGalaxy feature is checked against
the original client (same requests, same files on disk). Outside sources were used only where analysis hit a wall: the protobuf
schema (gog_protocols, CC0) and, as a reference, the Comet project.

## License

GPL-3.0-or-later, see [LICENSE](LICENSE). `proto/gog_protocols` is CC0.
