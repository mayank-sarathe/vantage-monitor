# Installing Vantage

## Supported systems

Vantage needs GTK 4.14+, libadwaita 1.5+, systemd and cgroup v2.

| Distribution | Works? |
|---|---|
| Ubuntu 24.04 and newer | Yes |
| Zorin OS 18, Linux Mint 22, Pop!_OS 24.04 | Yes (Ubuntu 24.04 base) |
| Debian 13 (trixie) and newer | Yes |
| Ubuntu 22.04, Debian 12 | No, libadwaita is too old |

Check your versions:

```bash
dpkg -s libgtk-4-1 libadwaita-1-0 | grep -E '^(Package|Version)'
```

Only Zorin OS 18.2 has been tested so far. Please report results on other systems.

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
4. Installs Vantage and the libraries it needs.

Check the key before trusting it. The fingerprint should be
`8586 0325 F05C F837 A8F1  E1B7 D7BE 5B9D 92C5 36B5`:

```bash
gpg --show-keys /usr/share/keyrings/vantage-archive-keyring.gpg
```

## From the .deb package

```bash
wget https://github.com/mayank-sarathe/vantage-monitor/releases/download/v0.1.1/vantage_0.1.1_amd64.deb
```

```bash
sudo apt install ./vantage_0.1.1_amd64.deb
```

`apt` installs the libraries it depends on. The package puts:

- the program in `/usr/bin/vantage`
- the launcher in `/usr/share/applications/org.vantage.Vantage.desktop`
- the icon in `/usr/share/icons/hicolor/scalable/apps/org.vantage.Vantage.svg`

## From source

### 1. Install the build tools

Ubuntu 24.04 and its derivatives ship Rust 1.85 under versioned names:

```bash
sudo apt install -y git build-essential pkg-config libgtk-4-dev libadwaita-1-dev rustc-1.85 cargo-1.85
```

Debian 13 ships it as the default:

```bash
sudo apt install -y git build-essential pkg-config libgtk-4-dev libadwaita-1-dev rustc cargo
```

Alternatively, install Rust with [rustup](https://rustup.rs) and only the libraries from apt:

```bash
sudo apt install -y git build-essential pkg-config libgtk-4-dev libadwaita-1-dev
```

Any Rust from 1.85 on works with the committed `Cargo.lock`.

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
works, not something Vantage adds.

## Troubleshooting

**The app does not appear in the app grid.** Log out and back in, or run
`update-desktop-database ~/.local/share/applications` for a user install.

**`rustc 1.xx is not supported by the following package`.** Your Rust is older than 1.85.
Install `rustc-1.85 cargo-1.85` (Ubuntu 24.04) or use rustup.

**`Package gtk4 was not found`** during the build. Install `libgtk-4-dev libadwaita-1-dev pkg-config`.

**Run does nothing for a Node project.** Vantage starts it through your login shell so that
version managers such as nvm are loaded. Check the log from the row's ⋮ menu → Show log.

**The window opens but an old version shows.** Vantage is single-instance. Quit the running one
(Ctrl+Q) before starting a new build.

**Lots of `Theme parser error` lines in the terminal.** Those come from the desktop theme's own
CSS, not from Vantage, and are harmless.
