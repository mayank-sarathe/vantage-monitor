# Vantage build and install helpers.
#   make                     build the release binary
#   sudo make install        install for all users under /usr/local
#   make install PREFIX=~/.local    install for your user only (no sudo)
#   make deb                 build a .deb for this machine's release into dist/
#   make release             build the publishable .deb on Ubuntu 22.04 (needs Docker)
#   make test-distros        install and run it on every supported release (needs Docker)

# Ubuntu 24.04 ships Rust 1.85 as cargo-1.85 / rustc-1.85; elsewhere plain cargo is used.
CARGO ?= $(shell command -v cargo-1.85 2>/dev/null || echo cargo)
RUSTC ?= $(shell command -v rustc-1.85 2>/dev/null || echo rustc)
PREFIX ?= /usr/local
DESTDIR ?=
APP_ID := org.vantage.Vantage

.PHONY: build install uninstall deb release test-distros clean

build:
	RUSTC=$(RUSTC) $(CARGO) build --release --locked

install:
	install -Dm755 target/release/vantage $(DESTDIR)$(PREFIX)/bin/vantage
	install -Dm644 assets/vantage.svg $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/$(APP_ID).svg
	install -Dm644 data/$(APP_ID).metainfo.xml $(DESTDIR)$(PREFIX)/share/metainfo/$(APP_ID).metainfo.xml
	install -Dm644 data/$(APP_ID).desktop $(DESTDIR)$(PREFIX)/share/applications/$(APP_ID).desktop
	sed -i 's|^Exec=vantage|Exec=$(PREFIX)/bin/vantage|' $(DESTDIR)$(PREFIX)/share/applications/$(APP_ID).desktop
	-update-desktop-database $(DESTDIR)$(PREFIX)/share/applications 2>/dev/null
	-gtk-update-icon-cache -f -t $(DESTDIR)$(PREFIX)/share/icons/hicolor 2>/dev/null

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/vantage
	rm -f $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/$(APP_ID).svg
	rm -f $(DESTDIR)$(PREFIX)/share/metainfo/$(APP_ID).metainfo.xml
	rm -f $(DESTDIR)$(PREFIX)/share/applications/$(APP_ID).desktop

deb: build
	./scripts/build-deb.sh

# The package to publish: built on Ubuntu 22.04 so it runs on every supported release.
release:
	./scripts/build-release.sh

# Install and run the release package on each supported release. Needs Docker.
# Unit tests for the parsers and the pure logic.
test:
	$(CARGO) test --locked

test-distros:
	@for img in ubuntu:22.04 ubuntu:24.04 ubuntu:26.04 debian:12 debian:13; do ./scripts/test-distro.sh $$img || exit 1; done

clean:
	$(CARGO) clean
	rm -rf dist
