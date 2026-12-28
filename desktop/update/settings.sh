#!/usr/bin/env bash
# Prints the settings that let this build of the app update itself, or nothing when it can't.
# A release uses the owner's key. Any other build makes a key that is thrown away and looks for its
# update on the same computer, so that `try/` can install a real one.
# Usage: settings.sh <release|test> <where a test keeps its key>
set -euo pipefail
from="https://github.com/$GITHUB_REPOSITORY/releases/latest/download/eru-update.json"
local=false
if [ "$1" = test ]; then
  npx -y @tauri-apps/cli@2.13.1 signer generate --ci -p "" -f -w "$2" >&2
  UPDATE_PUBLIC_KEY=$(cat "$2.pub")
  from=http://127.0.0.1:8123/eru-update.json
  local=true
elif [ -z "${UPDATE_PUBLIC_KEY:-}" ] || [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
  echo "::warning::There is no key for updates, so this version can't update itself. See desktop/README.md." >&2
  exit 0
fi
printf '{"bundle":{"createUpdaterArtifacts":true},"plugins":{"updater":{"pubkey":"%s","endpoints":["%s"],"requireSignedVersion":true,"dangerousInsecureTransportProtocol":%s}}}\n' \
  "$UPDATE_PUBLIC_KEY" "$from" "$local"
