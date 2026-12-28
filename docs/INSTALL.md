# Installing Vantage Monitor

## Supported systems

| Distribution | Works? |
|---|---|
| Ubuntu 22.04, 24.04, 26.04 | Yes, tested in CI |
| Debian 12, 13 | Yes, tested in CI |
| Zorin OS 17 / 18, Linux Mint 21 / 22, Pop!_OS 22.04 / 24.04 | Expected to (same base), not tested separately |
| Ubuntu 20.04, Debian 11 | No: no libadwaita, and past end of life |

Vantage Monitor needs GTK 4.6+, libadwaita 1.1+, systemd and cgroup v2. Check your versions:

```bash
dpkg -s libgtk-4-1 libadwaita-1-0 | grep -E '^(Package|Version)'
```

The full picture, including what "tested" means, is in [COMPATIBILITY.md](COMPATIBILITY.md).

## From the apt repository (recommended)

```bash
curl -fsSL https://mayank-sarathe.github.io/vantage-monitor/vantage-archive-keyring.gpg | sudo tee /usr/share/keyrings/vantage-archive-keyring.gpg > /dev/null
```

```bash
echo "deb [arch=amd64 signed-by=/usr/share/keyrings/vantage-archive-keyring.gpg] https://mayank-sarathe.github.io/vantage-monitor stable main" | sudo tee /etc/apt/sources.list.d/vantage.list
```

```bash
sudo apt update
```

```bash
sudo apt install vantage
```

What each step does:

1. Downloads the repository's public signing key into `/usr/share/keyrings/`. apt uses it to
   check that package lists really come from this project.
2. Adds one line to `/etc/apt/sources.list.d/`. `signed-by=` limits that key to this repository
   only, so it cannot vouch for packages from anywhere else.
3. Refreshes apt's package lists.
4. Installs Vantage Monitor and the libraries it needs.

Check the key before trusting it. The fingerprint should be
`46D6 252B 1D3A AB16 5A1D  37BF 2ED9 722A C277 1F19`:

```bash
gpg --show-keys /usr/share/keyrings/vantage-archive-keyring.gpg
```

## From the .deb package

```bash
wget https://github.com/mayank-sarathe/vantage-monitor/releases/download/v0.2.0/vantage_0.2.0_amd64.deb
```

```bash
sudo apt install ./vantage_0.2.0_amd64.deb
```

`apt` installs the libraries it depends on. The package puts:

- the program in `/usr/bin/vantage`
- the launcher in `/usr/share/applications/org.vantage.Vantage.desktop`
- the icon in `/usr/share/icons/hicolor/scalable/apps/org.vantage.Vantage.svg`

## From source

### 1. Install the build tools

Libraries and compiler, on every supported release:

```bash
sudo apt install -y git build-essential pkg-config curl libgtk-4-dev libadwaita-1-dev
```

Rust 1.85 or newer:

| Release | Command |
|---|---|
| Debian 13, Ubuntu 26.04 | `sudo apt install -y rustc cargo` |
| Ubuntu 24.04 | `sudo apt install -y rustc-1.85 cargo-1.85` |
| Ubuntu 22.04, Debian 12 | Packaged Rust is too old. Use [rustup](https://rustup.rs): `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh` |

A build made on your own machine links against that machine's libraries. It will run there and
on newer releases, not on older ones. The official package is built on Ubuntu 22.04 for that reason.

### 2. Build

```bash
git clone https://github.com/mayank-sarathe/vantage-monitor.git
```

```bash
cd vantage-monitor
```

```bash
make
```

The Makefile uses `cargo-1.85` when it exists and plain `cargo` otherwise. To choose yourself:

```bash
make CARGO=cargo RUSTC=rustc
```

The result is `target/release/vantage`, about 1 MB. You can run it directly without installing.

### 3. Install

System-wide (`/usr/local`):

```bash
sudo make install
```

Your user only (`~/.local`):

```bash
make install PREFIX=$HOME/.local
```

Or build a package and install that, so `apt` can remove it later:

```bash
make deb
```

```bash
sudo apt install ./dist/vantage_*.deb
```

## Docker access

The Containers page talks to Docker through `/var/run/docker.sock`. If it says Docker is not
available, add yourself to the `docker` group, then log out and back in:

```bash
sudo usermod -aG docker $USER
```

Being in the `docker` group is equivalent to having root on the machine. That is how Docker
works, not something Vantage Monitor adds.

## Troubleshooting

**The app does not appear in the app grid.** Log out and back in, or run
`update-desktop-database ~/.local/share/applications` for a user install.

**`rustc 1.xx is not supported by the following package`.** Your Rust is older than 1.85.
Install `rustc-1.85 cargo-1.85` (Ubuntu 24.04) or use rustup.

**`Package gtk4 was not found`** during the build. Install `libgtk-4-dev libadwaita-1-dev pkg-config`.

**Run does nothing for a Node project.** Vantage Monitor starts it through your login shell so that
version managers such as nvm are loaded. Check the log from the row's ⋮ menu → Show log.

**The window opens but an old version shows.** Vantage Monitor is single-instance. Quit the running one
(Ctrl+Q) before starting a new build.

**Lots of `Theme parser error` lines in the terminal.** Those come from the desktop theme's own
CSS, not from Vantage Monitor, and are harmless.
