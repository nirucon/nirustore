#!/usr/bin/env bash
# Remove NIRUSTORE: the program, its desktop entry and icon. Nothing it
# installed or updated is touched: those belong to the package manager,
# NIRUX and Flatpak.
#
#   ./uninstall.sh           keep its cache and its history
#   ./uninstall.sh --purge   also remove ~/.cache/nirustore and
#                            ~/.local/state/nirustore (the history and logs)
set -euo pipefail
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
STATE="${XDG_STATE_HOME:-$HOME/.local/state}"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}"
APPS="$DATA/applications"

rm -f "$HOME/.local/bin/nirustore" "$APPS/nirustore.desktop" "$DATA/icons/hicolor/scalable/apps/nirustore.svg"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS" >/dev/null 2>&1 || true

if [[ ${1:-} == --purge ]]; then
  rm -rf "$STATE/nirustore" "$CACHE/nirustore"
  printf "Removed NIRUSTORE, its cache and its history.\n"
else
  printf "Removed NIRUSTORE (--purge also removes its cache and history).\n"
fi
