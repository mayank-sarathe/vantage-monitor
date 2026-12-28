# Frequently asked questions

### Can I install it with `sudo apt install vantage`?

Yes, after adding Vantage Monitor's apt repository once. The three setup commands are in
[INSTALL.md](INSTALL.md#from-the-apt-repository-recommended). It cannot work with no setup at
all, because apt only installs from repositories your system has been told to trust, and Vantage Monitor
is not in the official Debian or Ubuntu archives. See
[PACKAGING.md](PACKAGING.md#how-sudo-apt-install-vantage-works).

### GitHub says "No packages published". Is something missing?

No. That box is for GitHub Packages (npm, Maven, NuGet, RubyGems, containers). Desktop
applications are distributed through **Releases**, which is where the `.deb` is.

### Is this ready for daily use?

It is an early release (0.2) tested on one machine. It only reads system information unless you press a
button, and every button that changes something asks first, so trying it is low risk. Do not
rely on it as your only way to see what is running yet. See
[Known limitations](../README.md#known-limitations) and the [roadmap](ROADMAP.md).

### Does it need root or a background service?

No to both. It runs as your user and only while its window is open.

### Does it send any data anywhere?

No. It makes no network connections.

### How is it different from GNOME System Monitor, Mission Center or btop?

Those show processes and hardware. Vantage Monitor is organised around **projects**: it ties dev
servers, containers and ports back to the folder they belong to and lets you start and stop a
whole project. It shows less hardware detail than those tools.

### How is it different from Portainer or Docker Desktop?

Those manage containers only, and run as a web service. Vantage Monitor is a small native window that
shows containers next to the non-container things a developer also runs.

### Why does memory look lower than in other tools?

"Used" is `MemTotal − MemAvailable`, which excludes cache the kernel can free instantly. Service
memory also excludes file and kernel cache. Per-process memory is resident size (RSS), which
counts shared libraries in full, so adding up processes gives more than the real total.

### The Containers page says Docker isn't available.

Docker is not installed or not running, or your user is not in the `docker` group. See
[INSTALL.md](INSTALL.md#docker-access).

### My project isn't detected, or Run isn't offered.

Vantage Monitor currently recognises `package.json` scripts (`dev`, `start`, `start:dev`) and Docker
Compose files, up to two folders deep. Check what it sees with `vantage --projects`. Other
project types are on the roadmap.

### How do I change the projects folder?

```bash
mkdir -p ~/.config/vantage && echo "~/work" > ~/.config/vantage/projects_dir
```

### Does it work on Ubuntu 22.04 or Debian 12?

Yes, since 0.2. The same package covers Ubuntu 22.04 to 26.04 and Debian 12 and 13, and each is
tested in CI. See [COMPATIBILITY.md](COMPATIBILITY.md).

### What about Ubuntu 20.04 or Debian 11?

No. They do not ship libadwaita, the toolkit Vantage Monitor is built on, and both are past end of life.

### Can I use it on Fedora or Arch?

It should build wherever GTK 4.6 and libadwaita 1.1 are available, but only Debian-family
systems have install instructions and nobody has tested the others. Reports are welcome.

### Why not Flatpak?

Vantage Monitor needs the host's `/proc`, cgroups and Docker socket. A Flatpak sandbox hides all three.
