#!/bin/sh
# Builds dist/vantage_<version>_<arch>.deb from the release binary.
# Run `make` first (or use `make deb`).
set -eu
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
ARCH=$(dpkg --print-architecture)
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
chmod 755 "$STAGE"

install -Dm755 "${VANTAGE_BIN:-target/release/vantage}" "$STAGE/usr/bin/vantage"
install -Dm644 assets/vantage.svg "$STAGE/usr/share/icons/hicolor/scalable/apps/org.vantage.Vantage.svg"
install -Dm644 data/org.vantage.Vantage.desktop "$STAGE/usr/share/applications/org.vantage.Vantage.desktop"
install -Dm644 data/org.vantage.Vantage.metainfo.xml "$STAGE/usr/share/metainfo/org.vantage.Vantage.metainfo.xml"
install -Dm644 LICENSE "$STAGE/usr/share/doc/vantage/copyright"
install -Dm644 README.md "$STAGE/usr/share/doc/vantage/README.md"

SIZE=$(du -sk "$STAGE" | cut -f1)
mkdir -p "$STAGE/DEBIAN"
cat > "$STAGE/DEBIAN/control" <<CONTROL
Package: vantage
Version: $VERSION
Section: utils
Priority: optional
Architecture: $ARCH
Installed-Size: $SIZE
Depends: libc6 (>= 2.35), libgtk-4-1 (>= 4.6), libadwaita-1-0 (>= 1.1), procps, util-linux, coreutils
Recommends: librsvg2-common, pkexec | policykit-1, xdg-utils
Suggests: docker.io | docker-ce
Maintainer: Vantage contributors <noreply@users.noreply.github.com>
Homepage: https://github.com/mayank-sarathe/vantage-monitor
Description: See and control what is running on this computer
 Vantage Monitor shows your projects and dev servers, Docker containers, listening
 ports and system services in one native GTK4 window, with CPU and memory for
 each, and lets you start and stop them.
CONTROL

mkdir -p dist
OUT="dist/vantage_${VERSION}_${ARCH}.deb"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT" >/dev/null
echo "Built $OUT"
