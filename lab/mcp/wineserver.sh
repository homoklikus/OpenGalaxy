#!/bin/sh
exec "$(dirname "$0")/wine-sesja.sh" wineserver "$@"
