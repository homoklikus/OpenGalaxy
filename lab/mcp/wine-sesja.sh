#!/bin/sh
# Uruchamia wine/wineserver ze zmiennymi sesji graficznej z systemd --user
# (gdy proces nadrzędny ich nie ma). Użycie: wine-sesja.sh wine|wineserver [arg...]
if [ -z "$DISPLAY" ]; then
  : "${XDG_RUNTIME_DIR:=/run/user/$(id -u)}"; export XDG_RUNTIME_DIR
  eval "$(systemctl --user show-environment 2>/dev/null | grep -E '^(DISPLAY|WAYLAND_DISPLAY|XAUTHORITY|XDG_RUNTIME_DIR|DBUS_SESSION_BUS_ADDRESS)=' | sed 's/^/export /')"
fi
prog="$1"; shift
exec "$prog" "$@"
