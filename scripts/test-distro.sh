#!/bin/sh
# Installs the built .deb on a clean distribution image and checks that it really runs:
# apt resolves the dependencies, the program starts, and the window renders.
#   scripts/test-distro.sh ubuntu:22.04 [output-dir]
# Needs Docker. Exits non-zero if any step fails.
set -eu
IMAGE=${1:?usage: test-distro.sh <image> [output-dir]}
cd "$(dirname "$0")/.."
OUT=${2:-dist/test}
NAME=$(echo "$IMAGE" | tr ':/' '--')
mkdir -p "$OUT"
docker run --rm -v "$PWD/dist":/dist:ro -v "$(cd "$OUT" && pwd)":/out -e NAME="$NAME" -e HOST_UID="$(id -u)" "$IMAGE" sh -c '
    set -eu
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    # The package under test, plus a virtual display to render into.
    apt-get install -y -qq --no-install-recommends /dist/vantage_*.deb xvfb xauth dbus-x11 fonts-dejavu-core librsvg2-common >/dev/null
    echo "libadwaita $(dpkg-query -W -f="\${Version}" libadwaita-1-0)  gtk4 $(dpkg-query -W -f="\${Version}" libgtk-4-1)  glibc $(dpkg-query -W -f="\${Version}" libc6)"
    vantage --text | head -1
    export GSK_RENDERER=cairo NO_AT_BRIDGE=1 VANTAGE_HOSTNAME=test
    for spec in "overview 1440x900 dark" "services 1100x760 light" "overview 640x800 dark"; do
        set -- $spec
        dbus-run-session -- xvfb-run -a -s "-screen 0 1920x1200x24" \
            vantage --theme "$3" --page "$1" --size "$2" --screenshot "/out/$NAME-$1-$2-$3.png" 2>"/out/$NAME-$1-$2.log" || true
        test -s "/out/$NAME-$1-$2-$3.png" || { echo "FAILED: no screenshot for $spec"; cat "/out/$NAME-$1-$2.log" | tail -5; exit 1; }
    done
    VANTAGE_NAVTEST=1 dbus-run-session -- xvfb-run -a vantage --screenshot /out/$NAME-nav.png 2>&1 | grep "navtest after click on row 4" || { echo "FAILED: navigation self-test"; exit 1; }
    chown -R "$HOST_UID" /out
    echo "PASS $NAME"
'
