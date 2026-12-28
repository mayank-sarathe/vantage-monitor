# Using Vantage Monitor

## Pages

### Overview
Four cards (CPU, Memory, Running, Open ports), a combined CPU and memory chart, a Resources
panel, Top apps, and the **Running now** table. The table groups every dev server, container
and app that has an open port by the project folder it runs from.

Turn on **System services** in the table header to also list system processes that listen on a port.

### Projects
One group per folder in your projects directory. Inside each group is one row per thing Vantage Monitor
knows how to run:

- an npm script (`dev`, then `start`, then `start:dev`, whichever exists first)
- a Docker Compose file (`docker compose up -d`)

A stopped row shows **Run**; a running row shows **Stop**. The group header runs or stops the
whole project. Folders with nothing runnable are collected under **Nothing to run**.

Vantage Monitor looks two folder levels deep and skips `node_modules`, `target`, `dist`, `build`,
virtual environments and hidden folders.

### Containers
All Docker containers, running or stopped, grouped by Compose project. **Start**, **Stop** and,
in the ⋮ menu, **Restart**.

### Ports
Every listening TCP port. The pill beside each name says whether the port is **Local only**
(reachable from this computer) or **Open to network** (reachable from other devices).

### Services
Running systemd services, with CPU, memory and whether they start at boot. **Stop…** offers
"stop now" or "stop and don't start at boot", and uses your system's password prompt.

Most system services are needed. Stop only what you recognise.

### History
CPU and memory for the last 15 minutes, 1 hour, 6 hours or 24 hours. Recorded only while
Vantage Monitor is open.

### Suspects
Dev servers and containers that have run for 30 minutes or more while using under 1% CPU on
average. These are often things you started and forgot. Vantage Monitor only lists them; nothing is
stopped automatically.

## Working with tables

| To do this | Do this |
|---|---|
| Sort | Click a column title. Click again to reverse, a third time to turn sorting off. |
| Fold a group | Click the arrow at the left of the group header. |
| Search | Type in the search box (Ctrl+F). It filters the current page. |
| Show only running | Use **Running only** on Projects and Containers. |
| More actions | Click **⋮** on a row. |

Values that are high turn amber, then red: CPU from 15% and 50%, memory from 600 MB and 2 GB.

## Stopping things

- **Stop** sends a normal quit request (SIGTERM) to a process, or asks Docker to stop a container
  (10 second grace period, data volumes are kept).
- **Force stop** ends it immediately (SIGKILL, or `docker kill`). Use it only when Stop does not work.
- For an npm dev server, Vantage Monitor also stops the `npm` wrapper that launched it, so it does not respawn.

## Command line

```text
vantage                               open the window
vantage --text                        print one snapshot and exit
vantage --projects                    list detected projects and run commands
vantage --start <folder>              start the runnable thing in that folder
vantage --page <name>                 open on overview, projects, containers, ports, services, history or suspects
vantage --theme <light|dark|system>   theme for this run only
vantage --system                      start with system services shown on the overview
vantage --size <W>x<H>                initial window size
vantage --screenshot <file.png>       render the window to a PNG and exit
```

## Environment variables

| Variable | Effect |
|---|---|
| `VANTAGE_PROJECTS` | Use this folder as the projects directory |
| `VANTAGE_HOSTNAME` | Show this name instead of the real hostname (useful for screenshots) |
| `VANTAGE_NAVTEST` | Run the sidebar navigation self-test and print the result |
| `GSK_RENDERER=cairo` | GTK setting: use the software renderer, which uses less memory |
