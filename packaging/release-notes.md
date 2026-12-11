Second preview release of OpenGalaxy, an unofficial GOG client for Linux.

## What's new since 0.1.0

- **Installer backup** – a new tab (and `og kopia`) that keeps the offline installers of every game you own on your own
  disk, e.g. an external drive: Windows, Linux and/or macOS, in your language, with owned DLC and extras. It shows which
  backups are missing or outdated, downloads the whole library in one queue, verifies every file against GOG's MD5
  checksums, replaces older installer versions only after the new ones are verified and shows how full the backup disk is.
  The backup is for your own use – please don't share the installers.
- **Binary patches for game updates** – updates use GOG's xdelta3 patches where available, like GOG Galaxy, instead of
  downloading every changed file in full (Prison Architect 101 → 102: 66 MB instead of 391 MB). Patches are checked
  against MD5 checksums; if anything doesn't match, the whole file is downloaded as before.
- **Leaderboards** – the SDK service now supports game leaderboards, and game pages get a *Leaderboards* tab with the top
  players and your rank. `og wyniki <game>` shows them in the terminal.
- **Fixes** – store side panel no longer overflows the window, sign-in screen cards fit their text and get a PL/EN
  switch, a second install of the same game no longer hides the first one, code clean-up.

## Downloads

- **`OpenGalaxy-x86_64.AppImage`** – portable version. Make it executable and run it:
  ```sh
  chmod +x OpenGalaxy-x86_64.AppImage
  ./OpenGalaxy-x86_64.AppImage            # graphical client
  ./OpenGalaxy-x86_64.AppImage og --help  # command-line tool
  ```
  Everything it writes stays next to the AppImage file: `config/`, `cache/`, `data/` (Wine prefixes), `Games/` and
  `Installers/`. Keep it in a folder of its own. 0.1.0 AppImages can update themselves from *Settings → About*.
- **`opengalaxy-linux-x86_64.tar.gz`** – the `opengalaxy` and `og` programs for a regular installation (XDG folders).
  An empty file named `portable` next to them switches to the portable layout.

Each file has a matching `.sha256` checksum. Built on Ubuntu 22.04 (glibc 2.35 or newer required); needs fontconfig,
and Wine or Proton for Windows games.

> OpenGalaxy is an unofficial, community-made client. It is not affiliated with, endorsed by or supported by
> GOG sp. z o.o., the GOG store or CD PROJEKT.
