#!/usr/bin/env bash
# Open the disk image, copy eru to Applications, open it, and check that its page answers.
set -euxo pipefail
hdiutil attach "$1" -mountpoint /tmp/eru-disk -nobrowse
cp -R /tmp/eru-disk/eru.app /Applications/
hdiutil detach /tmp/eru-disk
codesign --verify --deep --strict --verbose=2 /Applications/eru.app
lipo -archs /Applications/eru.app/Contents/MacOS/eru /Applications/eru.app/Contents/MacOS/eru-app || true
/Applications/eru.app/Contents/MacOS/eru --version

open /Applications/eru.app
port=
for _ in $(seq 60); do
  server=$(pgrep -f "MacOS/eru ui --app" || true)
  [ -n "$server" ] && port=$(lsof -nP -a -p "$server" -iTCP -sTCP:LISTEN -Fn | sed -n 's/^n127.0.0.1://p')
  [ -n "$port" ] && break
  sleep 1
done
curl -fsS "http://127.0.0.1:$port/api/state"
sleep 8
screencapture -x screenshot.png || true

kill -9 "$(pgrep -f MacOS/eru-app)"
sleep 2
if kill -0 "$server" 2>/dev/null; then echo "eru kept running"; exit 1; fi
