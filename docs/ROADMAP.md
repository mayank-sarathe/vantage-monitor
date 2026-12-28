# Roadmap

Vantage Monitor 0.x is an early release: it works on the machine it was built on and has not yet been
proven anywhere else. This page says what has to happen before it can honestly be called 1.0.

Nothing here is a promise or a date. Items move as people report what matters to them.

## Done

- **0.1.1:** a signed apt repository, so `sudo apt install vantage` and normal updates work.
- **0.2.0:** Ubuntu 22.04 and Debian 12 support, with every supported release installed and run in CI.
- **0.3.0:** the name Vantage Monitor, flat light and dark themes, unit tests for the parsers, and
  fixes from a security, reliability and accessibility audit.
- **0.4.0:** a phone layout for windows under 600 px, and new screenshots.

## Next: make it trustworthy

The goal is that a stranger can install it and rely on what it shows.

- **Keep the window responsive:** read `/proc` off the interface thread, show when data is stale,
  and pause while minimised.
- **Keyboard and screen-reader access** to table rows and controls.
- **Read the real clock tick and page size** from the system instead of assuming 100 Hz and 4 KB
  (see [INTERNALS.md](INTERNALS.md#known-assumptions)).
- **arm64 package** built in CI alongside amd64.
- **Settings window**: projects folder, refresh interval, suspect thresholds, default theme.
- **Verified on real desktops** beyond containers: Ubuntu, Debian, Linux Mint, Pop!_OS.

## Then: cover more of what developers run

- **More project types**: Python (`pyproject.toml`, `manage.py`), Go, Rust, PHP, `Makefile` and
  `Procfile` targets.
- **Custom run commands** per project, saved in the project folder or in Vantage Monitor's settings.
- **Podman** alongside Docker.
- **systemd user services** (`systemctl --user`), where many developer daemons live.
- **UDP ports** and the address family of each listener.
- **Restart** for dev servers, not only containers.

## 0.5: depth

- **Detail panel** for a selected row: full command, environment, open files, child processes,
  per-process CPU and memory history.
- **Disk and network I/O** per process and per container.
- **GPU** usage where the driver exposes it.
- **Live log view** that follows output, for things started from Vantage Monitor and for containers.
- **Notifications** when something becomes a suspect or a port opens to the network.

## 0.6: polish

- **Translations** (gettext) and right-to-left layout.
- **Accessibility pass**: screen reader labels, full keyboard navigation, contrast check.
- **Optional background mode** with a tray indicator, so history keeps recording.
- **Kubernetes** (kind, minikube, k3s) as a read-only page.

## What 1.0 means

Vantage Monitor is 1.0 when all of these are true:

1. It has automated tests and they run in CI on every change.
2. It has been used on real desktops of at least four distributions without layout or data errors.
3. It installs and updates through a signed apt repository.
4. Its settings and history file formats are documented and will stay compatible.
5. Every action that changes the system has been exercised by tests or by documented manual checks.
6. There are no known bugs that stop the wrong thing or lose data.

## How to influence this

Open an [issue](https://github.com/mayank-sarathe/vantage-monitor/issues) describing what you
tried to do and what was missing. Concrete use cases move items up.
