# Changelog

All notable changes to Vantage Monitor are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.4.0] - 2026-12-28

### Added
- A phone layout for windows under 600 px: two-line table rows, stacked headings. The window
  can now be 360 px wide (it was 620).
- `scripts/screenshots.sh` takes the README pictures from demo data in a container.

### Changed
- Card captions wrap instead of being cut off.

### Fixed
- `--screenshot` could capture a page before it showed the data it had just received.

## [0.3.0] - 2026-12-28

### Added
- Unit tests for the parsers and pure logic, run by `make test` and on every pull request.
- `--help` and `--version`.
- One file for colours (`src/theme.rs`) shared by the stylesheet and the charts.

### Changed
- The app is now called **Vantage Monitor**. The command (`vantage`), the package name, the app
  id and the settings folders are unchanged, so existing installs update as usual.
- Flat surfaces: no gradients, card shadows or coloured icon tiles. Stop buttons stay neutral
  until the pointer is on them.
- Secondary text, selected buttons, switches and the focus ring now meet contrast guidelines
  in both themes.
- Charts leave a gap where nothing was recorded instead of drawing a line across it.
- Before the first reading, figures show a dash instead of 0.
- An unknown option, a missing value or an impossible `--size` is now an error with a
  message. A screenshot that cannot be written exits with a failure code.

### Fixed
- Loopback addresses written as IPv6 (`::ffff:127.0.0.1`) were labelled "Open to network".
- "Copy command" did not quote the folder name, so a crafted folder name could run a command
  when the copied text was pasted into a terminal.
- A history file with a future date stopped all further recording; impossible values in it
  (NaN, infinity) were shown as measurements.
- Starting Vantage a second time built a second hidden window and doubled the sampling.
- A `package.json` that was a pipe or a link to an endless device froze the background
  sampler or exhausted memory; one starting with a byte-order mark was ignored.
- A hung `systemctl` or `df` could stall the window or hold back Docker results.
- Every launch recorded a false 0% CPU sample.
- Programs such as "nextcloud" or "phpstorm" were classed as dev servers.
- A process with non-UTF-8 bytes in its name was left out of every total.
- A Stop button could keep pointing at an old process id after a dev server restarted.

## [0.2.0] - 2026-12-18

### Added
- **Ubuntu 22.04 and Debian 12 support.** One package now runs on Ubuntu 22.04, 24.04 and 26.04
  and on Debian 12 and 13. The minimum libraries dropped from GTK 4.14 / libadwaita 1.5 to
  GTK 4.6 / libadwaita 1.1.
- CI installs and runs the package on all five releases for every change.
- `scripts/build-release.sh` builds the release package in an Ubuntu 22.04 container;
  `scripts/test-distro.sh` installs and exercises it on a clean image.
- `docs/COMPATIBILITY.md`.

### Security
- The apt repository signing key was replaced after the first key was committed to the public
  repository by mistake. Users who added the repository earlier must download the new key.
  See [SECURITY.md](SECURITY.md#2026-12-18-apt-repository-signing-key-replaced).

### Changed
- Dialogs, the sidebar and responsive layout switching no longer rely on libadwaita 1.4+ widgets
  (see `src/compat.rs`).
- A window asked to open small now opens small; the layout is chosen before the window appears.

### Fixed
- The Services page showed "-0.0%" CPU and an empty group when no service was found. It now
  shows 0.0% and an explanatory empty state.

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
