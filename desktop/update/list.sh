#!/usr/bin/env bash
# Writes eru-update.json, which tells the app where the newest version is and how it is signed.
# Usage: list.sh <version> <address of the folder with the downloads> <folder with the signatures>
set -euo pipefail
entry() { printf '"%s":{"url":"%s/%s","signature":"%s"}' "$1" "$2" "$3" "$(tr -d '\r\n' < "$4")"; }
list=()
if [ -f "$3/windows.sig" ]; then
  list+=("$(entry windows-x86_64 "$2" eru-windows-setup.exe "$3/windows.sig")")
fi
if [ -f "$3/macos.sig" ]; then
  for kind in aarch64 x86_64; do
    list+=("$(entry "darwin-$kind" "$2" eru-macos-update.tar.gz "$3/macos.sig")")
  done
fi
[ ${#list[@]} -gt 0 ] || { echo "no signatures in $3" >&2; exit 1; }
(IFS=,; printf '{"version":"%s","platforms":{%s}}\n' "$1" "${list[*]}") > eru-update.json
