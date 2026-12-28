# Packaging and distribution

How Vantage Monitor reaches a user's machine, why it works the way it does today, and what is planned.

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

## How `sudo apt install vantage` works

`apt` can only install what is listed in a repository your system is configured to trust. There
are three ways a program gets there:

| Route | What it takes | Result for the user |
|---|---|---|
| **Debian / Ubuntu official archives** | A Debian maintainer sponsors the package, it passes policy review, then waits for a distribution release. Months to years. | `sudo apt install vantage` with no setup |
| **A project-run apt repository** | The project hosts a signed repository and users add it once. | One-time setup, then `sudo apt install vantage` and automatic updates |
| **A Launchpad PPA** (Ubuntu only) | A Launchpad account and a source package build. | `sudo add-apt-repository ppa:…`, then `sudo apt install vantage` |

Vantage Monitor uses the second route since 0.1.1. The repository is served from this project's GitHub
Pages at `https://mayank-sarathe.github.io/vantage-monitor`. Setup commands are in
[INSTALL.md](INSTALL.md#from-the-apt-repository-recommended). The official archives are a later
goal, once the project is stable enough to be worth a maintainer's time.

### Repository layout

The `gh-pages` branch holds a standard Debian repository:

| Path | Purpose |
|---|---|
| `pool/main/v/vantage/*.deb` | The packages, every published version |
| `dists/stable/main/binary-amd64/Packages(.gz)` | Index of packages with sizes and checksums |
| `dists/stable/Release` | Checksums of the index files |
| `dists/stable/InRelease`, `Release.gpg` | The same, signed |
| `vantage-archive-keyring.gpg` / `.asc` | The public signing key |

The chain of trust is: your keyring verifies `InRelease`; `InRelease` lists the checksum of
`Packages`; `Packages` lists the checksum of each `.deb`. Changing any file breaks the chain and
apt refuses it.

### Signing key

- Type: ed25519, signing only. Fingerprint `46D6 252B 1D3A AB16 5A1D  37BF 2ED9 722A C277 1F19`.
- It is used for this repository and nothing else.
- It is the second key. The first was revoked on 2026-12-18 after being published by mistake;
  see [SECURITY.md](../SECURITY.md#2026-12-18-apt-repository-signing-key-replaced).
- The private half lives only on the maintainer's machine. It is never committed.
- It expires in December 2029. Before then it will be extended and the published public key
  updated; users re-run the key download step.

### Updating the repository

[`scripts/build-apt-repo.sh`](../scripts/build-apt-repo.sh) regenerates everything from the
packages in `dist/`, keeping older versions already in the pool:

```bash
git worktree add ../vantage-pages gh-pages
```

```bash
./scripts/build-apt-repo.sh ../vantage-pages
```

Then commit and push inside `../vantage-pages`.

## Verifying a download

```bash
wget https://github.com/mayank-sarathe/vantage-monitor/releases/download/v0.3.0/SHA256SUMS
```

```bash
sha256sum -c SHA256SUMS
```

It should print `vantage_0.3.0_amd64.deb: OK`.

Inspect a package before installing it:

```bash
dpkg-deb --info vantage_0.3.0_amd64.deb
```

```bash
dpkg-deb --contents vantage_0.3.0_amd64.deb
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
| Depends | `libgtk-4-1 (>= 4.6)`, `libadwaita-1-0 (>= 1.1)`, `libc6 (>= 2.35)` | The toolkit the binary links against, at the versions in Ubuntu 22.04 |
| Depends | `procps`, `util-linux`, `coreutils` | `kill`, `setsid` and `df`, which Vantage Monitor calls |
| Recommends | `librsvg2-common` | Renders the SVG logo |
| Recommends | `pkexec` or `policykit-1` | Password prompt for stopping system services |
| Recommends | `xdg-utils` | Opening folders and browser links |
| Suggests | `docker.io` or `docker-ce` | Only needed for the Containers page |

## One package for every release

The release package is built inside an Ubuntu 22.04 container, the oldest supported release:

```bash
./scripts/build-release.sh
```

A program linked against old libraries runs with newer ones, but not the other way round.
Building on 22.04 therefore gives one `.deb` that installs on Ubuntu 22.04 through 26.04 and
Debian 12 and 13. Then each release is checked:

```bash
./scripts/test-distro.sh debian:12
```

`make deb` still exists for a quick local package, but that one is only good for your own
release and newer. Always publish the output of `build-release.sh`.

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
3. `./scripts/build-release.sh`, run `./scripts/test-distro.sh` for each supported image, then generate the checksum: `cd dist && sha256sum *.deb > SHA256SUMS`.
4. Commit, tag `v<version>`, push.
5. `gh release create v<version> dist/*.deb dist/SHA256SUMS`.
6. Update the apt repository (see above) so `apt upgrade` picks up the new version.

CI (`.github/workflows/build.yml`) builds the package in an Ubuntu 22.04 container and installs
and runs it on all five supported releases for every push.

## Other formats

| Format | Status | Notes |
|---|---|---|
| `.deb` and apt repository | Available | Debian and Ubuntu families, amd64 |
| Flatpak | Not planned for now | The sandbox hides the host's `/proc`, cgroups and Docker socket, which are exactly what Vantage Monitor reads. It would need broad host permissions that defeat the point. |
| Snap | Not planned | Same confinement problem; would need classic confinement. |
| `.rpm` (Fedora, openSUSE) | Wanted | The code should work; nobody has tested or packaged it yet. |
| AUR (Arch) | Wanted | A `PKGBUILD` contribution is welcome. |
| AppImage | Possible | Would bundle GTK and libadwaita, making it much larger. |
