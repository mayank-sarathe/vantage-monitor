# Frequently asked questions

### Why can't I just run `sudo apt install vantage`?

Because apt only installs from repositories your system already trusts, and Vantage is not in
one yet. Downloading the `.deb` and running `sudo apt install ./vantage_0.1.0_amd64.deb` is a
real apt installation with dependency handling and clean removal; what is missing is automatic
updates. A signed apt repository is planned. The full explanation is in
[PACKAGING.md](PACKAGING.md#why-there-is-no-sudo-apt-install-vantage-yet).

### GitHub says "No packages published". Is something missing?

No. That box is for GitHub Packages (npm, Maven, NuGet, RubyGems, containers). Desktop
applications are distributed through **Releases**, which is where the `.deb` is.

### Is this ready for daily use?

It is a 0.1 release tested on one machine. It only reads system information unless you press a
button, and every button that changes something asks first, so trying it is low risk. Do not
rely on it as your only way to see what is running yet. See
[Known limitations](../README.md#known-limitations) and the [roadmap](ROADMAP.md).

### Does it need root or a background service?

No to both. It runs as your user and only while its window is open.

### Does it send any data anywhere?

No. It makes no network connections.

### How is it different from GNOME System Monitor, Mission Center or btop?

Those show processes and hardware. Vantage is organised around **projects**: it ties dev
servers, containers and ports back to the folder they belong to and lets you start and stop a
whole project. It shows less hardware detail than those tools.

### How is it different from Portainer or Docker Desktop?

Those manage containers only, and run as a web service. Vantage is a small native window that
shows containers next to the non-container things a developer also runs.

### Why does memory look lower than in other tools?

"Used" is `MemTotal − MemAvailable`, which excludes cache the kernel can free instantly. Service
memory also excludes file and kernel cache. Per-process memory is resident size (RSS), which
counts shared libraries in full, so adding up processes gives more than the real total.

### The Containers page says Docker isn't available.

Docker is not installed or not running, or your user is not in the `docker` group. See
[INSTALL.md](INSTALL.md#docker-access).

### My project isn't detected, or Run isn't offered.

Vantage currently recognises `package.json` scripts (`dev`, `start`, `start:dev`) and Docker
Compose files, up to two folders deep. Check what it sees with `vantage --projects`. Other
project types are on the roadmap.

### How do I change the projects folder?

```bash
mkdir -p ~/.config/vantage && echo "~/work" > ~/.config/vantage/projects_dir
```

### Can I use it on Fedora or Arch?

It should build wherever GTK 4.14 and libadwaita 1.5 are available, but only Debian-family
systems have install instructions and nobody has tested the others. Reports are welcome.

### Why not Flatpak?

Vantage needs the host's `/proc`, cgroups and Docker socket. A Flatpak sandbox hides all three.
