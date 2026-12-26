#!/usr/bin/env bash
# Open the disk image, copy eru to Applications, open it, and check that its page answers.
set -euxo pipefail
hdiutil attach "$1" -mountpoint /tmp/eru-disk -nobrowse
cp -R /tmp/eru-disk/eru.app /Applications/
hdiutil detach /tmp/eru-disk
codesign --verify --deep --strict --verbose=2 /Applications/eru.app
for f in eru eru-app; do lipo "/Applications/eru.app/Contents/MacOS/$f" -verify_arch arm64 x86_64; done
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

# With "Keep eru running" on, the window can be closed and eru starts at login.
agent=~/Library/LaunchAgents/io.github.jkaral.eru.plist
[ ! -e "$agent" ]
always_on() { curl -fsS -H 'Content-Type: application/json' -d "{\"on\":$1}" "http://127.0.0.1:$port/api/always-on"; sleep 3; }
find_port() {
  for _ in $(seq 30); do
    server=$(pgrep -f "MacOS/eru ui --app" || true)
    port=
    [ -n "$server" ] && port=$(lsof -nP -a -p "$server" -iTCP -sTCP:LISTEN -Fn | sed -n 's/^n127.0.0.1://p')
    [ -n "$port" ] && return
    sleep 1
  done
  return 1
}
always_on true
plutil -lint "$agent"
grep -q -- '--hidden' "$agent"
kill -9 "$(pgrep -f MacOS/eru-app)"
sleep 2
# The way macOS starts it at login.
launchctl bootstrap "gui/$(id -u)" "$agent"
find_port
sleep 5
curl -fsS "http://127.0.0.1:$port/api/state" >/dev/null
pgrep -f "MacOS/eru-app --hidden"
# Turned off without a window: nothing is left.
always_on false
[ ! -e "$agent" ]
if pgrep -f MacOS/eru; then echo "eru stayed although it was turned off"; exit 1; fi

open /Applications/eru.app
find_port
sleep 5
kill -9 "$(pgrep -f MacOS/eru-app)"
sleep 2
if kill -0 "$server" 2>/dev/null; then echo "eru kept running"; exit 1; fi
