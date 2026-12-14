Security update of OpenGalaxy, an unofficial GOG client for Linux. **Everyone on 0.1.0 or 0.2.0 should update.**

## Fixed

- **SDK service token leak.** While a game started by OpenGalaxy was running, any local program could connect to the
  Galaxy SDK service on `127.0.0.1:9977`, pose as any game you own and receive a game token and a refresh token for
  your GOG account. The service now answers only programs running as the same user and hands out a token only to
  the game OpenGalaxy launched; other requests are refused and reported. Thanks to irori, whose service guards its
  port the same way, for the idea.

Nothing else changed since 0.2.0 – see the [0.2.0 notes](https://github.com/homoklikus/OpenGalaxy/releases/tag/v0.2.0)
for the installer backup, binary patches and leaderboards.

## Downloads

- **`OpenGalaxy-x86_64.AppImage`** – portable version: `chmod +x OpenGalaxy-x86_64.AppImage` and run it
  (`./OpenGalaxy-x86_64.AppImage og --help` for the command-line tool). Everything it writes stays next to the file.
  Existing AppImages update themselves from *Settings → About → Check for updates*.
- **`opengalaxy-linux-x86_64.tar.gz`** – `opengalaxy` and `og` for a regular installation (XDG folders).

Each file has a matching `.sha256` checksum. Requires glibc 2.35 or newer and fontconfig; Windows games need Wine or Proton.

> OpenGalaxy is an unofficial, community-made client. It is not affiliated with, endorsed by or supported by
> GOG sp. z o.o., the GOG store or CD PROJEKT.
