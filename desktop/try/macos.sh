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

# An update from inside the app: the page's button fetches it, and the new eru opens by itself.
[ -d update ] || exit 0
(cd update && exec python3 -m http.server 8123 --bind 127.0.0.1) &
files=$!
# On a busy machine it can take half a minute to answer, and eru tries only once per click.
curl -fsS --retry 120 --retry-delay 1 --retry-connrefused -o /dev/null http://127.0.0.1:8123/eru-update.json
touch /Applications/eru.app/Contents/old
open /Applications/eru.app
find_port
state() { curl -fsS "http://127.0.0.1:$port/api/state" | python3 -c "import json, sys; print(json.load(sys.stdin)['update'])"; }
for _ in $(seq 20); do [[ $(state) == *"'installs': True"* ]] && break; sleep 1; done
before=$(pgrep -f MacOS/eru-app)
still_open() { kill -0 "$before" 2>/dev/null || kill -0 "$old_server" 2>/dev/null; }
old_server=$server
curl -fsS -X POST "http://127.0.0.1:$port/api/update"
for _ in $(seq 60); do
  # For a moment, the old one and the new one are both there.
  now=$(pgrep -f MacOS/eru-app | grep -vx "$before" || true)
  [ -n "$now" ] && ! still_open && break
  state || true
  sleep 1
done
[ -n "$now" ]
if still_open; then echo "the old eru stayed open after the update"; exit 1; fi
[ ! -e /Applications/eru.app/Contents/old ]
codesign --verify --deep --strict /Applications/eru.app
find_port
curl -fsS "http://127.0.0.1:$port/api/state" >/dev/null
kill "$files"
kill -9 "$now"
