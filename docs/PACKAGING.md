# Packaging and distribution

How Vantage reaches a user's machine, why it works the way it does today, and what is planned.

## What is published today

| Thing | Where | What it is |
|---|---|---|
| Source code | The `main` branch | Everything needed to build |
| `vantage_<version>_amd64.deb` | [GitHub Releases](https://github.com/mayank-sarathe/vantage-monitor/releases) | The installable package |
| `SHA256SUMS` | Same release | Checksum to verify the download |

### About the "Packages" box on the repository page

The repository sidebar says "No packages published". That refers to **GitHub Packages**, a
registry for npm, Maven, NuGet, RubyGems and container images. It does not host `.deb` files,
so there is nothing to publish there. For a desktop application, **Releases** is the right
place, and that is where the package lives.

## Why there is no `sudo apt install vantage` yet

`apt` can only install what is listed in a repository your system is configured to trust. There
are three ways a program gets there:

| Route | What it takes | Result for the user |
|---|---|---|
| **Debian / Ubuntu official archives** | A Debian maintainer sponsors the package, it passes policy review, then waits for a distribution release. Months to years. | `sudo apt install vantage` with no setup |
| **A project-run apt repository** | The project hosts a signed repository (for example on GitHub Pages) and users add it once. | One-time setup, then `sudo apt install vantage` and automatic updates |
| **A Launchpad PPA** (Ubuntu only) | A Launchpad account and a source package build. | `sudo add-apt-repository ppa:…`, then `sudo apt install vantage` |

Vantage 0.1.0 uses none of these yet, so you download the `.deb` and hand it to apt directly:

```bash
sudo apt install ./vantage_0.1.0_amd64.deb
```

This is still a real apt install: apt resolves and installs the dependencies, records the
package, and `sudo apt remove vantage` removes it cleanly. What it does not give you is
**automatic updates**, because apt has no repository to check.

A project-run, signed apt repository is planned for 0.2 (see [ROADMAP.md](ROADMAP.md)). The
official archives are a later goal, once the project is stable enough to be worth a maintainer's time.

## Verifying a download

```bash
wget https://github.com/mayank-sarathe/vantage-monitor/releases/download/v0.1.0/SHA256SUMS
```

```bash
sha256sum -c SHA256SUMS
```

It should print `vantage_0.1.0_amd64.deb: OK`.

Inspect a package before installing it:

```bash
dpkg-deb --info vantage_0.1.0_amd64.deb
```

```bash
dpkg-deb --contents vantage_0.1.0_amd64.deb
```

## What the package contains

| Path | Purpose |
|---|---|
| `/usr/bin/vantage` | The program (one binary, about 1 MB) |
| `/usr/share/applications/org.vantage.Vantage.desktop` | App-grid launcher |
| `/usr/share/icons/hicolor/scalable/apps/org.vantage.Vantage.svg` | Icon |
| `/usr/share/metainfo/org.vantage.Vantage.metainfo.xml` | AppStream data for software centres |
| `/usr/share/doc/vantage/` | README and licence |

It has no maintainer scripts: nothing runs as root during install or removal, and no service is
started.

### Dependencies

| Field | Packages | Why |
|---|---|---|
| Depends | `libgtk-4-1 (>= 4.14)`, `libadwaita-1-0 (>= 1.5)`, `libc6` | The toolkit the binary links against |
| Depends | `procps`, `util-linux`, `coreutils` | `kill`, `setsid` and `df`, which Vantage calls |
| Recommends | `librsvg2-common` | Renders the SVG logo |
| Recommends | `pkexec` or `policykit-1` | Password prompt for stopping system services |
| Recommends | `xdg-utils` | Opening folders and browser links |
| Suggests | `docker.io` or `docker-ce` | Only needed for the Containers page |

## How the package is built

`make deb` runs [`scripts/build-deb.sh`](../scripts/build-deb.sh), which:

1. reads the version from `Cargo.toml` and the architecture from `dpkg --print-architecture`;
2. copies the binary, launcher, icon, metadata and docs into a temporary tree laid out as `/usr/...`;
3. writes `DEBIAN/control` with the fields above;
4. runs `dpkg-deb --root-owner-group --build`, so files are owned by root without needing root to build.

This produces a **binary package** directly. It is not a Debian **source package** (no
`debian/` directory, no `debhelper`), which is what the official archives and Launchpad require.
Adding one is part of the path to those routes.

## Cutting a release

1. Update `version` in `Cargo.toml` and add a section to `CHANGELOG.md`.
2. Add a `<release>` line to `data/org.vantage.Vantage.metainfo.xml`.
3. `make deb`, then generate the checksum: `cd dist && sha256sum *.deb > SHA256SUMS`.
4. Commit, tag `v<version>`, push.
5. `gh release create v<version> dist/*.deb dist/SHA256SUMS`.

CI (`.github/workflows/build.yml`) builds the binary and the package on a clean Ubuntu 24.04
runner for every push, which is what keeps the build instructions honest.

## Other formats

| Format | Status | Notes |
|---|---|---|
| `.deb` | Available | Debian and Ubuntu families |
| Flatpak | Not planned for now | The sandbox hides the host's `/proc`, cgroups and Docker socket, which are exactly what Vantage reads. It would need broad host permissions that defeat the point. |
| Snap | Not planned | Same confinement problem; would need classic confinement. |
| `.rpm` (Fedora, openSUSE) | Wanted | The code should work; nobody has tested or packaged it yet. |
| AUR (Arch) | Wanted | A `PKGBUILD` contribution is welcome. |
| AppImage | Possible | Would bundle GTK and libadwaita, making it much larger. |
