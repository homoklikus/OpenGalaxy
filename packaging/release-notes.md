First preview release of OpenGalaxy, an unofficial GOG client for Linux.

## Downloads

- **`OpenGalaxy-x86_64.AppImage`** – portable version. Make it executable and run it:
  ```sh
  chmod +x OpenGalaxy-x86_64.AppImage
  ./OpenGalaxy-x86_64.AppImage            # graphical client
  ./OpenGalaxy-x86_64.AppImage og --help  # command-line tool
  ```
  Everything it writes stays next to the AppImage file: `config/` (sign-in and settings), `cache/`, `data/`
  (Wine prefixes, play sessions), `Games/` (default install folder) and `Installers/` (offline installers).
  Keep the AppImage in its own folder. It does not add itself to the application menu unless you run it with
  `--integracja`.
- **`opengalaxy-linux-x86_64.tar.gz`** – the `opengalaxy` and `og` programs for a regular installation (XDG folders).
  Put an empty file named `portable` next to them to get the same portable layout as the AppImage.

Each file has a matching `.sha256` checksum. Built on Ubuntu 22.04 (glibc 2.35 or newer required); needs
fontconfig, and Wine or Proton for Windows games.

## What works

Sign-in through GOG's own page, library, installing and updating native and Windows games (with Wine/Proton
runners), offline installers, cloud saves, achievements service for games, friends and chat, the GOG store
(purchases open on gog.com), download queue with speed limits, Polish and English interface.

This is an early version – please report problems in Issues.

> OpenGalaxy is an unofficial, community-made client. It is not affiliated with, endorsed by or supported by
> GOG sp. z o.o., the GOG store or CD PROJEKT.
