#!/usr/bin/env bash
# Install the .deb, open eru, check that its window's page answers, and remove it again.
set -euxo pipefail
deb=$(realpath "$1")
sudo apt-get update -q
sudo apt-get install -y -q "$deb" xvfb imagemagick curl
eru --version
if ldd /usr/bin/eru /usr/bin/eru-app | grep "not found"; then exit 1; fi

Xvfb :77 -screen 0 1360x920x24 &
xvfb=$!
export DISPLAY=:77
sleep 2
eru-app &
app=$!
server=
for _ in $(seq 60); do
  server=$(pgrep -P $app -x eru || true)
  port=$(sudo ss -ltnp | sed -n "s/.*127.0.0.1:\([0-9]*\) .*pid=${server:-none},.*/\1/p")
  [ -n "$port" ] && break
  sleep 1
done
curl -fsS "http://127.0.0.1:$port/api/state"
sleep 8
import -window root screenshot.png

# Even if the window crashes, nothing may be left running.
kill -9 $app
sleep 2
if kill -0 "$server" 2>/dev/null; then echo "eru kept running"; exit 1; fi
kill $xvfb
sudo apt-get remove -y -q eru
[ ! -e /usr/bin/eru ]
