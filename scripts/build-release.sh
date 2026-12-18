#!/bin/sh
# Builds the release .deb inside an Ubuntu 22.04 container, so it runs on every supported
# distribution. Needs Docker. Output: dist/vantage_<version>_<arch>.deb
set -eu
cd "$(dirname "$0")/.."
IMAGE=vantage-build:22.04
docker build -q -t "$IMAGE" -f packaging/Dockerfile.build packaging >/dev/null
mkdir -p dist .build-release
docker run --rm \
    --user "$(id -u):$(id -g)" \
    -v "$PWD":/src \
    -e HOME=/tmp \
    -e CARGO_HOME=/src/.build-release/cargo-home \
    -e CARGO_TARGET_DIR=/src/.build-release/target \
    -e VANTAGE_BIN=/src/.build-release/target/release/vantage \
    "$IMAGE" sh -c 'cargo build --release --locked && ./scripts/build-deb.sh'
