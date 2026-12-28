#!/bin/sh
# Retakes the README screenshots from demo data. Needs Docker; run scripts/build-release.sh
# first. The X server runs in a second container so it does not show up as a process in the
# pictures.
set -eu
cd "$(dirname "$0")/.."
BIN=$PWD/.build-release/target/release/vantage
OUT=$PWD/docs/screenshots
test -x "$BIN" || { echo "Run scripts/build-release.sh first."; exit 1; }
docker build -q -t vantage-shots packaging/screenshots >/dev/null
VOL=vantage-shots-x11
docker volume create "$VOL" >/dev/null
X=$(docker run -d --rm -v "$VOL":/tmp/.X11-unix vantage-shots Xvfb :99 -ac -screen 0 1920x1200x24)
trap 'docker stop "$X" >/dev/null; docker volume rm "$VOL" >/dev/null' EXIT
sleep 2
docker run --rm -e DISPLAY=:99 -v "$VOL":/tmp/.X11-unix -v "$BIN":/usr/local/bin/vantage:ro -v "$OUT":/out vantage-shots \
    sh -c "sh /demo.sh && chown $(id -u):$(id -g) /out/*.png"
