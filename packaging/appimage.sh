#!/usr/bin/env bash
# Builds dist/OpenGalaxy-x86_64.AppImage from already compiled release binaries.
#   cargo build --release && packaging/appimage.sh
# APPIMAGETOOL may point to an existing appimagetool; otherwise it is downloaded into dist/.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${1:-$ROOT/target/release}"
OUT="$ROOT/dist"
APPDIR="$OUT/AppDir"
NAME="OpenGalaxy-x86_64.AppImage"

rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications"
install -m755 "$BIN/opengalaxy" "$BIN/og" "$APPDIR/usr/bin/"
install -m755 "$ROOT/packaging/AppRun" "$APPDIR/AppRun"
install -m644 "$ROOT/packaging/opengalaxy.desktop" "$APPDIR/opengalaxy.desktop"
install -m644 "$ROOT/packaging/opengalaxy.desktop" "$APPDIR/usr/share/applications/opengalaxy.desktop"
for s in 32 48 64 128 256; do
    d="$APPDIR/usr/share/icons/hicolor/${s}x${s}/apps"
    mkdir -p "$d"
    install -m644 "$ROOT/crates/og-ui/ikony-aplikacji/opengalaxy-$s.png" "$d/opengalaxy.png"
done
install -m644 "$ROOT/crates/og-ui/ikony-aplikacji/opengalaxy-256.png" "$APPDIR/opengalaxy.png"
ln -sf opengalaxy.png "$APPDIR/.DirIcon"
install -m644 "$ROOT/LICENSE" "$APPDIR/usr/share/LICENSE"

TOOL="${APPIMAGETOOL:-$OUT/appimagetool-x86_64.AppImage}"
if [ ! -x "$TOOL" ]; then
    # fixed version and checksum: this tool produces the file users run
    curl -fsSL -o "$TOOL" https://github.com/AppImage/appimagetool/releases/download/1.9.0/appimagetool-x86_64.AppImage
    echo "46fdd785094c7f6e545b61afcfb0f3d98d8eab243f644b4b17698c01d06083d1  $TOOL" | sha256sum -c - || { rm -f "$TOOL"; exit 1; }
    chmod +x "$TOOL"
fi
rm -f "$OUT/$NAME"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$TOOL" --no-appstream "$APPDIR" "$OUT/$NAME"
(cd "$OUT" && sha256sum "$NAME" > "$NAME.sha256")
echo "$OUT/$NAME"
