# Internals

Exactly where each number in Vantage Monitor comes from and how it is calculated. Read
[ARCHITECTURE.md](ARCHITECTURE.md) first for the overall structure.

## Processes

Source: one pass over `/proc/<pid>/` for every numeric directory, each refresh.

| Value | Read from | Calculation |
|---|---|---|
| Name | `/proc/<pid>/stat` field 2 (`comm`) | If it is `MainThread` (Node renames its main thread), the file name of `/proc/<pid>/exe` is used instead |
| CPU % now | `stat` fields 14 + 15 (`utime` + `stime`, in clock ticks) | `(ticks_now − ticks_before) / (CLK_TCK × seconds_between) × 100`. 100% means one full core. |
| Average CPU % | same, plus field 22 (`starttime`) and `/proc/uptime` | `total_ticks / CLK_TCK / age_seconds × 100` |
| Memory | `stat` field 24 (`rss`, in pages) | `pages × page size`. This is resident memory and counts shared pages in full. |
| Uptime | field 22 and `/proc/uptime` | `uptime − starttime / CLK_TCK` |
| Working folder | `/proc/<pid>/cwd` | Used to attach the process to a project |

`stat` is split at the **last** `)` because a process name may itself contain spaces and brackets.

### Whole-machine CPU

From the first line of `/proc/stat`. Busy time is everything except `idle` and `iowait`; the
user/system split shown in the Resources panel is `user + nice` and `system + irq + softirq`
as a share of the interval. The per-core bars use the `cpuN` lines the same way.

### Memory breakdown

From `/proc/meminfo`:

| Shown as | Formula |
|---|---|
| Used ("apps") | `MemTotal − MemAvailable` |
| Cache | `Cached + Buffers + SReclaimable`, capped at `MemAvailable` |
| Free | `MemAvailable − Cache` |
| Swap used | `SwapTotal − SwapFree` |

`MemAvailable` is the kernel's own estimate of what can be handed to a new program without
swapping, which is why "used" here is lower than `MemTotal − MemFree`.

## Listening ports

1. Read `/proc/net/tcp` and `/proc/net/tcp6`. Keep rows whose state column is `0A` (`LISTEN`).
   Each row gives the local address, port and the socket's **inode**.
2. For each of the user's processes, read the symlinks in `/proc/<pid>/fd/`. A socket appears as
   `socket:[<inode>]`.
3. Match inodes to find the owner.

Step 2 only works for processes the current user may inspect. Sockets owned by other users are
listed without a process; well-known ports (22, 53, 80, 443, 631, 3306, 5432, 6379) get a
descriptive name instead.

A port is flagged **Open to network** when its bind address is not a loopback address
(`127.0.0.0/8`, `::1`).

## Project attribution

Given a process's working folder, in order:

1. the folder directly under the configured projects directory that contains it;
2. otherwise the folder directly under any directory named `projects` or `Projects`;
3. otherwise the nearest ancestor containing `.git`;
4. otherwise the nearest ancestor containing `package.json`, `Cargo.toml`, `pyproject.toml`,
   `go.mod` or a Compose file.

Containers are attributed through the `com.docker.compose.project.working_dir` label.

## Containers

Transport: plain HTTP/1.1 over the unix socket `/var/run/docker.sock`, written by hand (no
Docker SDK). Responses use chunked transfer encoding, so the client includes a de-chunker.

| Action | Request |
|---|---|
| List | `GET /containers/json?all=1` |
| Start | `POST /containers/<id>/start` |
| Stop | `POST /containers/<id>/stop?t=10` |
| Restart | `POST /containers/<id>/restart` |
| Force stop | `POST /containers/<id>/kill` |

Status 204 and 304 count as success.

Resource use is **not** taken from Docker's stats endpoint, which streams and is slow. It is read
from the container's cgroup, `/sys/fs/cgroup/system.slice/docker-<id>.scope/`:

| Value | File | Calculation |
|---|---|---|
| CPU % | `cpu.stat` → `usage_usec` | change in microseconds ÷ wall-clock interval |
| Memory | `memory.current`, `memory.stat` → `inactive_file` | `current − inactive_file` (the same rule `docker stats` uses) |
| Uptime | `cgroup.procs` | age of the first process in the cgroup |

This path assumes Docker's **systemd cgroup driver** with cgroup v2, the default on current
Ubuntu and Debian. With the `cgroupfs` driver the path differs and stats show as zero.

## Services

Each directory `/sys/fs/cgroup/system.slice/<unit>.service` with at least one process is a
running service.

| Value | File | Calculation |
|---|---|---|
| CPU % | `cpu.stat` → `usage_usec` | as for containers |
| Memory | `memory.current`, `memory.stat` | `current − inactive_file − active_file − slab_reclaimable` |
| Tasks | `cgroup.procs` | number of lines |

The memory formula matters. `memory.current` includes file cache and reclaimable kernel caches
charged to the cgroup. A service that only walked the filesystem once (a cron job, for example)
can show gigabytes there while really using under a megabyte.

Descriptions and boot state come from `systemctl list-units` and `systemctl list-unit-files`,
cached for 30 seconds.

Stopping a service runs `pkexec systemctl stop <unit>` (or `disable --now`). polkit shows the
authentication dialog; Vantage Monitor only learns whether the command succeeded.

## Starting and stopping

**Run, npm script:** `setsid -f $SHELL -l -i -c "cd '<dir>' && exec npm run <script>"`, with
output appended to `~/.local/state/vantage/logs/<project>-<part>.log`. The login, interactive
shell is deliberate: version managers such as nvm are set up in shell startup files.

**Run, Compose:** `docker compose up -d` in the folder.

**Stop, process:** `SIGTERM` to the process and to the wrappers that launched it. A parent is
treated as a wrapper only if it has the same working folder and is `npm…` or `sh -c`. Interactive
shells and terminals are never signalled.

**Force stop:** the same set with `SIGKILL`.

## Suspects

A dev server or container is listed when both are true:

- it has been running for 30 minutes or more;
- its average CPU since start is under 1%.

Using the average since start means the rule works the moment Vantage Monitor opens, without needing to
have watched the process.

## Refresh and cost

- The window refreshes every 3 seconds, only while visible.
- `/proc` is scanned on the main thread; on the development machine with about 300 processes this
  takes 30 to 60 ms.
- Docker, `systemctl` and project discovery run on a background thread. Project discovery runs
  every tenth cycle (30 seconds).
- Tables update labels in place and rebuild widgets only when the set of rows changes.
- History keeps one sample per refresh in memory and appends to disk every 30 seconds.

## Known assumptions

These are hard-coded today and are on the [roadmap](ROADMAP.md) to fix:

| Assumption | Value | Where it breaks |
|---|---|---|
| Clock ticks per second | 100 | Kernels built with a different `USER_HZ` (rare) would show scaled CPU figures |
| Page size | 4 KB | arm64 kernels with 16 KB or 64 KB pages would under-report memory |
| Docker socket path | `/var/run/docker.sock` | Rootless Docker and Podman use a per-user socket |
| Docker cgroup layout | `system.slice/docker-<id>.scope` | The `cgroupfs` driver, or cgroup v1 |
| Only `system.slice` services | | User services and other slices are not shown |
| IPv4 and IPv6 TCP only | | UDP listeners are not shown |
