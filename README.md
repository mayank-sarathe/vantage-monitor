<p align="center">
  <img src="assets/vantage.svg" width="96" alt="Vantage Monitor logo">
</p>
<h1 align="center">Vantage Monitor</h1>
<p align="center">
  See and control everything running on your Linux machine, in one native window.
</p>
<p align="center">
  <a href="https://github.com/mayank-sarathe/vantage-monitor/actions/workflows/build.yml"><img src="https://github.com/mayank-sarathe/vantage-monitor/actions/workflows/build.yml/badge.svg" alt="Build"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
  <img src="https://img.shields.io/badge/GTK-4.6%2B-4a86cf" alt="GTK 4.6+">
  <img src="https://img.shields.io/badge/Ubuntu-22.04%2B-E95420" alt="Ubuntu 22.04+">
  <img src="https://img.shields.io/badge/Debian-12%2B-A81D33" alt="Debian 12+">
  <img src="https://img.shields.io/badge/platform-Linux-lightgrey" alt="Platform: Linux">
</p>

<picture>
  <source media="(max-width: 600px)" srcset="docs/screenshots/phone-overview-light.png">
  <img src="docs/screenshots/overview-dark.png" alt="Vantage Monitor overview">
</picture>

## Contents

- [What it is](#what-it-is)
- [Features](#features)
- [Screenshots](#screenshots)
- [Requirements](#requirements)
- [Install](#install)
- [Usage](#usage)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Configuration](#configuration)
- [How it works](#how-it-works)
- [Privacy and permissions](#privacy-and-permissions)
- [Known limitations](#known-limitations)
- [Roadmap](#roadmap)
- [Documentation](#documentation)
- [Uninstall](#uninstall)
- [Contributing](#contributing)
- [How this project was built](#how-this-project-was-built)
- [License](#license)

## What it is

Linux has good tools for each layer of what runs on a developer machine: a system monitor for
processes, Docker tools for containers, `ss` for ports, `systemctl` for services. None of them
answers the everyday question in one place: **what is running right now, which project does it
belong to, what is it costing me, and how do I stop it?**

Vantage Monitor joins those layers. It groups dev servers, containers and open ports by the project
folder they belong to, shows CPU and memory for each, and lets you start and stop them.

It is a native GTK4 / libadwaita app written in Rust. No Electron, no web view, no background
daemon, no root.

## Features

**Overview**
- CPU, memory, running workloads and open ports at a glance
- Combined CPU and memory chart (5 minutes, 1 hour, 6 hours)
- Resource panel: CPU, memory, swap, disk and per-core load
- Top apps by memory or CPU
- Everything running, grouped by project

**Projects**
- Finds your project folders and what can be run in them (`package.json` scripts and Docker Compose files)
- **Run** and **Stop** buttons that follow the real state
- Open the folder, open `localhost:PORT` in the browser, view the log, copy the command

**Containers**
- Docker containers grouped by Compose project
- Start, stop, restart, with CPU and memory per container

**Ports**
- Every listening TCP port, the process that owns it, and its project
- Flags ports that are reachable from other devices, not just this machine

**Services**
- Running systemd services with their real memory use (page cache excluded)
- Stop or disable through the system's own password prompt (polkit)

**History and Suspects**
- CPU and memory history for up to 24 hours
- "Suspects": dev servers and containers that have run for 30 minutes or more at under 1% average CPU, so forgotten ones are easy to spot

**General**
- Light and dark themes with their own palette
- Adapts to the window: a phone layout under 600 px, a tablet layout up to 1060 px, desktop layouts above
- Sort any column, fold groups, search the current page, "Running only" filter
- Normal stop and force stop

## Screenshots

### Desktop

<table>
<tr>
<td valign="top"><img src="docs/screenshots/overview-light.png" alt="Overview, light theme" width="100%"><br><sub>Overview, light</sub></td>
<td valign="top"><img src="docs/screenshots/projects-dark.png" alt="Projects, dark theme" width="100%"><br><sub>Projects, dark</sub></td>
</tr>
</table>
<table>
<tr>
<td valign="top"><img src="docs/screenshots/ports-light.png" alt="Ports, light theme" width="100%"><br><sub>Ports: local only or open to the network</sub></td>
<td valign="top"><img src="docs/screenshots/history-dark.png" alt="History, dark theme" width="100%"><br><sub>History, dark</sub></td>
</tr>
</table>
<table>
<tr>
<td valign="top"><img src="docs/screenshots/services-light.png" alt="Services, light theme" width="100%"><br><sub>System services</sub></td>
<td></td>
</tr>
</table>

### Tablet and half-screen

<table>
<tr>
<td valign="top"><img src="docs/screenshots/tablet-overview-dark.png" alt="Overview on a tablet-width window" width="100%"><br><sub>Overview, 820 px</sub></td>
<td valign="top"><img src="docs/screenshots/tablet-projects-light.png" alt="Projects on a tablet-width window" width="100%"><br><sub>Projects, 820 px</sub></td>
</tr>
</table>

### Phone

<table>
<tr>
<td valign="top"><img src="docs/screenshots/phone-overview-light.png" alt="Overview on a phone-width window" width="100%"><br><sub>Overview</sub></td>
<td valign="top"><img src="docs/screenshots/phone-projects-dark.png" alt="Projects on a phone-width window" width="100%"><br><sub>Projects</sub></td>
<td valign="top"><img src="docs/screenshots/phone-ports-light.png" alt="Ports on a phone-width window" width="100%"><br><sub>Ports</sub></td>
</tr>
</table>

The phone and tablet pictures show the same Linux app in a window of that width. There is no
Android or iOS version, and it has not yet been tried on a Linux phone or with touch.

The pictures use demo projects and example history, except the Services page, which shows the
ordinary system services of a real machine. `scripts/screenshots.sh` retakes the demo ones.

## Requirements

Vantage Monitor runs on Debian-family systems from Ubuntu 22.04 and Debian 12 onwards:

| Tested release | Also covers (same base, not tested separately) |
|---|---|
| Ubuntu 22.04 LTS | Zorin OS 17, Linux Mint 21, Pop!_OS 22.04 |
| Ubuntu 24.04 LTS | Zorin OS 18, Linux Mint 22, Pop!_OS 24.04 |
| Ubuntu 26.04 LTS | |
| Debian 12 (bookworm) | LMDE 6 |
| Debian 13 (trixie) | LMDE 7 |

Every release in the left column is installed and run in CI on each change. What that does and
does not prove is explained in [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md).

- It needs GTK 4.6 or newer, libadwaita 1.1 or newer, systemd and cgroup v2.
- Optional: Docker, for the Containers page. Your user must be in the `docker` group.
- Ubuntu 20.04 and Debian 11 are not supported: they ship no libadwaita and are past end of life.

## Install

### Option 1: the apt repository (recommended)

Add Vantage Monitor's signed repository once, and it installs and updates like any other package.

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

Open **Vantage Monitor** from your app grid, or run `vantage` in a terminal. Updates arrive with your
normal `sudo apt upgrade`.

The first command installs the key that proves packages come from this project. The second tells
apt where the repository is and that only that key may sign it. Key fingerprint:
`46D6 252B 1D3A AB16 5A1D  37BF 2ED9 722A C277 1F19`.

The repository carries 64-bit Intel/AMD (amd64) packages. On other architectures, build from source.

### Option 2: download the .deb

If you prefer not to add a repository, download the package from the
[latest release](https://github.com/mayank-sarathe/vantage-monitor/releases/latest) and install it.
You will not get automatic updates this way.

```bash
wget https://github.com/mayank-sarathe/vantage-monitor/releases/download/v0.4.0/vantage_0.4.0_amd64.deb
```

```bash
sudo apt install ./vantage_0.4.0_amd64.deb
```

### Option 3: build from source

Install the libraries and build tools:

```bash
sudo apt update
```

```bash
sudo apt install -y git build-essential pkg-config curl libgtk-4-dev libadwaita-1-dev
```

Vantage Monitor needs Rust 1.85 or newer. Debian 13 and Ubuntu 26.04 have it in apt:

```bash
sudo apt install -y rustc cargo
```

Ubuntu 24.04 has it under a versioned name:

```bash
sudo apt install -y rustc-1.85 cargo-1.85
```

On Ubuntu 22.04 and Debian 12 the packaged Rust is too old, so install it with [rustup](https://rustup.rs):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

**Then, on any of them**

```bash
git clone https://github.com/mayank-sarathe/vantage-monitor.git
```

```bash
cd vantage-monitor
```

```bash
make
```

Install for all users:

```bash
sudo make install
```

Or install for your user only, without sudo:

```bash
make install PREFIX=$HOME/.local
```

You can also build your own package with `make deb`; it lands in `dist/`.

More detail, including Rust via rustup and troubleshooting, is in [docs/INSTALL.md](docs/INSTALL.md).

## Usage

Open Vantage Monitor and pick a page from the sidebar. The full guide is in [docs/USAGE.md](docs/USAGE.md).

- **Stop** asks before it does anything. **Force stop** is in the same dialog for things that will not quit.
- The **⋮** button on a row has the extra actions: open in browser, open folder, show log, copy.
- Click a column title to sort; click the arrow on a group to fold it.

Command line:

```text
vantage                     open the window
vantage --text              print one snapshot in the terminal and exit
vantage --projects          list the projects found and how each would be run
vantage --theme dark        use a theme for this run (light, dark or system)
vantage --page ports        open on a specific page
```

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+1 … Ctrl+7 | Switch page |
| Ctrl+F | Search the current page |
| Ctrl+R or F5 | Refresh now |
| Ctrl+Q | Quit |

## Configuration

| What | Where |
|---|---|
| Projects folder | The first of `~/Development/projects`, `~/Projects`, `~/projects`, `~/Code`, `~/code`, `~/dev`, `~/src`, `~/workspace` that exists |
| Set your own projects folder | Put the path in `~/.config/vantage/projects_dir`, or set `VANTAGE_PROJECTS` |
| Theme | Menu → Appearance. Saved in `~/.config/vantage/theme` |
| History | `~/.local/state/vantage/history.csv` (last 24 hours) |
| Logs of things you start | `~/.local/state/vantage/logs/` |

Example:

```bash
mkdir -p ~/.config/vantage && echo "~/work" > ~/.config/vantage/projects_dir
```

## How it works

Vantage Monitor reads what the kernel already publishes and does not install anything that runs in the background.

| Data | Source |
|---|---|
| Processes, CPU, memory, uptime | `/proc` |
| Listening ports and their owners | `/proc/net/tcp`, `/proc/net/tcp6`, `/proc/<pid>/fd` |
| Service and container resource use | cgroup v2 under `/sys/fs/cgroup` |
| Containers | Docker Engine API over `/var/run/docker.sock` |
| Services | `systemctl` |

It refreshes every 3 seconds while its window is open. Once a minute it also runs `df` for
disk use. A minimised window still counts as open today, so it keeps refreshing.
The design is described in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Privacy and permissions

- **No network use.** Vantage Monitor makes no outbound connections and collects no telemetry.
- **No root.** It runs as your user. It can stop your own processes and, through the `docker` group, your containers.
- **System services** are stopped through `pkexec`, so the password prompt is your system's own and Vantage Monitor never sees the password.
- **Nothing is stopped without a confirmation dialog.**

See [SECURITY.md](SECURITY.md) for how to report a problem.

## Known limitations

This is an early release (0.4). Being straightforward about its state:

- It has been used on **one real desktop** (Zorin OS 18.2, GNOME 46, Wayland). The other releases are verified by installing and rendering in containers, which does not cover a real desktop session.
- Start, stop and restart of **Docker containers**, and stopping **system services**, have had little real-world testing.
- Project detection understands Node (`package.json`) and Docker Compose only. Python, Go, Rust and others are not detected yet.
- Ports owned by other users show without a process name, because that needs root.
- History is only recorded while Vantage Monitor is open.
- Kubernetes is not supported.
- English only.

Bug reports are welcome: [open an issue](https://github.com/mayank-sarathe/vantage-monitor/issues).

## Roadmap

The 0.x releases are early. The plan towards 1.0, in short:

| Version | Focus |
|---|---|
| Next | A window that stays responsive, keyboard and screen-reader access, a settings window, an arm64 package |
| Then | More project types (Python, Go, Rust), Podman, user services, UDP ports |
| Later | Detail panel, disk and network I/O, live logs, notifications |
| Before 1.0 | Translations, accessibility, optional background mode |

The full list, and what 1.0 has to mean, is in [docs/ROADMAP.md](docs/ROADMAP.md).

## Documentation

| Document | What it covers |
|---|---|
| [docs/INSTALL.md](docs/INSTALL.md) | Supported systems, every install method, troubleshooting |
| [docs/USAGE.md](docs/USAGE.md) | Each page, table controls, command line, environment variables |
| [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md) | Supported releases, how they are tested, how the range was decided |
| [docs/FAQ.md](docs/FAQ.md) | Common questions |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Source layout, data flow, design decisions |
| [docs/INTERNALS.md](docs/INTERNALS.md) | Where every number comes from and how it is calculated |
| [docs/PACKAGING.md](docs/PACKAGING.md) | How it is distributed, the `.deb`, releasing |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Plan towards 1.0 |

## Uninstall

If you installed the package:

```bash
sudo apt remove vantage
```

If you added the apt repository, remove it too:

```bash
sudo rm /etc/apt/sources.list.d/vantage.list /usr/share/keyrings/vantage-archive-keyring.gpg
```

If you used `make install`, run the matching `make uninstall` (with the same `PREFIX`).

To also remove your settings and history:

```bash
rm -rf ~/.config/vantage ~/.local/state/vantage
```

## Contributing

Contributions are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md). Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## How this project was built

Vantage Monitor was designed and directed by its maintainer and written with the help of an AI coding
assistant (Claude Code). Treat it like any young project: read the code before trusting it with
anything important, and report what you find.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
