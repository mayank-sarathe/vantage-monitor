# Architecture

Vantage Monitor is one Rust binary using `gtk4` 0.9 and `libadwaita` 0.7, restricted to the APIs of
GTK 4.6 and libadwaita 1.1 (see [COMPATIBILITY.md](COMPATIBILITY.md)). There is no daemon and no
privileged helper. Everything is read from interfaces the kernel, systemd and Docker already expose.

## Source layout

| File | Responsibility |
|---|---|
| `src/main.rs` | Command-line flags; starts the window or a headless mode |
| `src/compat.rs` | Stand-ins for newer GTK/libadwaita APIs, so one binary runs from Ubuntu 22.04 up |
| `src/collect.rs` | Reads `/proc`: every process, CPU from tick deltas, listening sockets and their owners, project attribution |
| `src/sys.rs` | Machine-wide numbers: CPU split, per-core load, load average, memory breakdown, swap, disk, uptime |
| `src/docker.rs` | Minimal HTTP client over the Docker unix socket; container list, cgroup stats, start/stop/restart/kill |
| `src/services.rs` | systemd services from `system.slice` cgroups plus `systemctl` metadata |
| `src/projects.rs` | Finds project folders and what can be run in them; starts them detached |
| `src/bg.rs` | Background thread that samples Docker, services and projects |
| `src/pages.rs` | Turns collected data into table rows, one function per page |
| `src/table.rs` | The shared table widget: columns, sorting, folding, usage bars, row menus |
| `src/actions.rs` | Everything that changes the system: stop, force stop, run, service control, log viewer |
| `src/history.rs` | CPU/memory samples, CSV persistence, charts drawn with cairo |
| `src/theme.rs`, `src/theme.css` | Design tokens: the light and dark palettes, and the stylesheet that uses them. Charts read the same palettes |
| `src/app.rs` | Window, sidebar, breakpoints, refresh loop |

## Data flow

1. A GLib timer fires every 3 seconds while the window is visible.
2. `Collector::snapshot()` and `sys::Sampler::sample()` read `/proc` on the main thread (tens of milliseconds).
3. Slower sources (Docker socket, `systemctl`, project discovery) run on a background thread and
   are read from a shared, mutex-guarded snapshot.
4. `pages::*_rows()` builds rows for the visible page only.
5. `Table::set()` compares a signature of the rows with the previous one. If only numbers changed
   it updates labels in place; it rebuilds widgets only when rows were added, removed or reordered.

## Design decisions

**Project attribution.** A process belongs to the folder directly under the projects directory
that contains its working directory; failing that, the nearest ancestor with `.git`; failing
that, the nearest ancestor with a project marker file.

**CPU.** Per-process CPU is the change in `utime + stime` between two snapshots. Average CPU
since start (used by Suspects) is total ticks divided by process age, so it works immediately.

**Service memory.** `memory.current` minus page cache and reclaimable kernel slab. Without this,
a service that merely read many files appears to use gigabytes.

**Container stats** come from the container's cgroup rather than the Docker stats API, which is
slow and streams.

**Starting projects.** npm scripts are started with `setsid -f $SHELL -l -i -c …` so they are
detached from Vantage Monitor and inherit the user's login environment (nvm, asdf and similar).

**Privilege.** Vantage Monitor never runs as root. Service control goes through `pkexec systemctl`, so
polkit shows its own dialog.

**Responsive layout.** A zero-height strip across the top of the window reports its width on
every resize. Four thresholds (600, 1060, 1280 and 1700 px) select one of five layouts, which change
the sidebar, which columns show, and how the overview panels are arranged. This replaces
libadwaita's breakpoints, which need 1.4. Column widths are fixed so they line up across groups
and do not shift as data changes.

**Navigation.** The sidebar changes page on row activation, not on selection, because GTK moves
the selection when keyboard focus shifts (for example on window resize).

## Testing

`cargo test` (or `make test`) runs the unit tests: the parsers for `/proc`, Docker and
`systemctl` output, project discovery, history loading, command-line checks and the colour
tokens. They do not cover the window, the row builders or any action (stop, run, service
control); those have no automated test yet. Three built-in checks cover part of that gap:

- `vantage --screenshot out.png --page <name> --size WxH` renders any page to a PNG without a
  screenshot tool. If the PNG comes out wider than the size asked for, the layout needs more
  width than that window has, which is how layout overflow is caught.
- `scripts/test-distro.sh <image>` installs the built package on a clean distribution image and
  runs the checks above there.
- `VANTAGE_NAVTEST=1 vantage --screenshot out.png` simulates selection drift and clicks in the
  sidebar and prints the resulting page and highlighted row.
