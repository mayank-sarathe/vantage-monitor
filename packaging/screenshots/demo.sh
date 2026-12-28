#!/bin/sh
# Runs inside the screenshot container: makes three demo projects, starts two small dev
# servers, seeds an hour of example history, then draws each page to /out.
set -eu
export HOME=/home/user VANTAGE_PROJECTS=/home/user/projects VANTAGE_HOSTNAME=workstation
export NO_AT_BRIDGE=1 GSK_RENDERER=cairo

server() { # folder, address, port
    mkdir -p "$VANTAGE_PROJECTS/$1"
    echo "require('http').createServer((q, r) => r.end('ok')).listen($3, '$2')" > "$VANTAGE_PROJECTS/$1/server.js"
    (cd "$VANTAGE_PROJECTS/$1" && exec node server.js) &
}
server blog 127.0.0.1 5173
server shop/api 0.0.0.0 3000
mkdir -p "$VANTAGE_PROJECTS/notes-app"
echo '{"scripts":{"dev":"vite"}}' > "$VANTAGE_PROJECTS/blog/package.json"
echo '{"scripts":{"start:dev":"nest start --watch"}}' > "$VANTAGE_PROJECTS/shop/api/package.json"
echo '{"scripts":{"dev":"next dev"}}' > "$VANTAGE_PROJECTS/notes-app/package.json"

mkdir -p "$HOME/.local/state/vantage"
now=$(date +%s)
awk -v now="$now" 'BEGIN { for (i = 3600; i > 0; i -= 30) {
    cpu = 22 + 14 * sin(i / 230) + 9 * sin(i / 71) + (i > 1500 && i < 1900 ? 28 : 0)
    mem = 6100000 + 700000 * sin(i / 800) + (i < 1900 ? 900000 : 0)
    printf "%d,%.1f,%d\n", now - i, cpu, mem } }' > "$HOME/.local/state/vantage/history.csv"
sleep 2

for spec in \
    "overview-dark overview 1440x900 dark" "overview-light overview 1440x900 light" \
    "projects-dark projects 1280x800 dark" "ports-light ports 1280x800 light" \
    "history-dark history 1280x800 dark" \
    "tablet-projects-light projects 820x980 light" "tablet-overview-dark overview 820x980 dark" \
    "phone-overview-light overview 390x844 light" "phone-projects-dark projects 390x844 dark" \
    "phone-ports-light ports 390x844 light"
do
    set -- $spec
    dbus-run-session -- vantage --page "$2" --size "$3" --theme "$4" --screenshot "/out/$1.png" 2>/dev/null
    echo "drew $1"
done
