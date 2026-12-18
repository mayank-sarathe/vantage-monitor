#!/bin/sh
# Builds (or updates) a signed apt repository from the packages in dist/.
#   scripts/build-apt-repo.sh <output-dir>
# Existing packages already in <output-dir>/pool are kept, so older versions stay installable.
# The signing key is chosen with VANTAGE_SIGNING_KEY (default: the current repository key,
# by fingerprint).
set -eu
OUT=${1:?usage: build-apt-repo.sh <output-dir>}
KEY=${VANTAGE_SIGNING_KEY:-46D6252B1D3AAB165A1D37BF2ED9722AC2771F19}
SRC="$(cd "$(dirname "$0")/.." && pwd)"

mkdir -p "$OUT/pool/main/v/vantage"
cp "$SRC"/dist/*.deb "$OUT/pool/main/v/vantage/"
cd "$OUT"

ARCHS=$(for f in pool/main/v/vantage/*.deb; do dpkg-deb -f "$f" Architecture; done | sort -u | tr '\n' ' ')
for arch in $ARCHS; do
    dir="dists/stable/main/binary-$arch"
    mkdir -p "$dir"
    dpkg-scanpackages --arch "$arch" --multiversion pool > "$dir/Packages" 2>/dev/null
    gzip -9 -k -f "$dir/Packages"
done

rm -f dists/stable/Release dists/stable/Release.gpg dists/stable/InRelease
apt-ftparchive \
    -o APT::FTPArchive::Release::Origin="Vantage" \
    -o APT::FTPArchive::Release::Label="Vantage" \
    -o APT::FTPArchive::Release::Suite="stable" \
    -o APT::FTPArchive::Release::Codename="stable" \
    -o APT::FTPArchive::Release::Architectures="$ARCHS" \
    -o APT::FTPArchive::Release::Components="main" \
    -o APT::FTPArchive::Release::Description="Vantage packages" \
    release dists/stable > Release.tmp
mv Release.tmp dists/stable/Release

gpg --batch --yes --local-user "$KEY" --armor --detach-sign -o dists/stable/Release.gpg dists/stable/Release
gpg --batch --yes --local-user "$KEY" --clearsign -o dists/stable/InRelease dists/stable/Release
gpg --batch --yes --export "$KEY" > vantage-archive-keyring.gpg
gpg --batch --yes --armor --export "$KEY" > vantage-archive-keyring.asc
touch .nojekyll
echo "apt repository updated in $OUT for: $ARCHS"
