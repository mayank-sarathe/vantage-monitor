# Changelog

All notable changes to Vantage are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.1.1] - 2026-12-18

### Fixed
- Processes are now attributed to a project when the projects directory is not literally named `projects` (for example `~/Code`).

### Added
- A signed apt repository, so `sudo apt install vantage` and updates through apt work.
- Documentation: roadmap, packaging, internals and FAQ.

## [0.1.0] - 2026-12-18

First public release.

### Added
- Overview with CPU, memory, running workloads and open ports, a combined load chart, a resources panel and top apps.
- Projects page: detects npm scripts and Docker Compose files, with state-aware Run and Stop.
- Containers page: Docker containers grouped by Compose project; start, stop, restart.
- Ports page: listening TCP ports with owner, project, and a local-only or open-to-network flag.
- Services page: systemd services with real memory use; stop or disable through polkit.
- History page: CPU and memory for up to 24 hours.
- Suspects page: long-running, idle dev servers and containers.
- Light and dark themes with a saved preference.
- Responsive layout from 620 px to full screen.
- Column sorting, foldable groups, page search, "Running only" filter.
- Row menu: open in browser, open folder, show log, copy.
- Normal stop and force stop.
- `.deb` packaging and a Makefile.
