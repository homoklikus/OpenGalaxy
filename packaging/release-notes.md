Important fixes for OpenGalaxy, an unofficial GOG client for Linux. **Everyone should update: earlier versions could
delete saved games.**

## Saved games

- **"Verify files" and game updates deleted save files that ship with a game** (for example `EOBDATA.SAV` in
  Eye of the Beholder). Such files now belong to the player and are never overwritten or removed.
- Uninstalling keeps small files that changed since installation, such as saves and settings, and asks before it starts.
- Cloud saves: a save deleted on another computer no longer replaces your local one with an empty file, and the
  default save of a freshly installed game no longer replaces your progress in the cloud.

## Security and privacy

- Signing out could be undone by a token refresh in the background, which wrote the account back to disk.
- Connection errors could show the account's refresh token.
- The account token is no longer sent to download servers outside gog.com.
- The ZIP library with 6 known vulnerabilities was replaced with a fixed version.

## Reliability

- Downloads no longer fail after 30 seconds. Interrupted installer downloads resume, and expired links are renewed.
- Achievements unlocked more than an hour into a game are saved (the game token was not renewed).
- A running game cannot be updated or uninstalled, and free disk space is checked before installing.
- Libraries with more than 500 entries are shown completely.

## Interface

- Unlocked achievements appear as desktop notifications.
- A game that fails to start says why. Signing in no longer freezes the window. Covers load faster.
- The notification switches for game updates and cloud save conflicts now work.

## Downloads

- **`OpenGalaxy-x86_64.AppImage`** – portable version: `chmod +x OpenGalaxy-x86_64.AppImage` and run it
  (`./OpenGalaxy-x86_64.AppImage og --help` for the command-line tool). Everything it writes stays next to the file.
  Existing AppImages update themselves from *Settings → About → Check for updates*; if that times out on a slow
  connection (the 30-second limit fixed here), download the file from this page and replace the old one.
- **`opengalaxy-linux-x86_64.tar.gz`** – `opengalaxy` and `og` for a regular installation (XDG folders).

Each file has a matching `.sha256` checksum. Requires glibc 2.35 or newer and fontconfig; Windows games need Wine or Proton.

> OpenGalaxy is an unofficial, community-made client. It is not affiliated with, endorsed by or supported by
> GOG sp. z o.o., the GOG store or CD PROJEKT.
