# Compatibility

Which systems Vantage Monitor runs on, how that was decided, and how it is checked.

## Supported releases

| Release | GTK | libadwaita | Tested |
|---|---|---|---|
| Ubuntu 22.04 LTS (jammy) | 4.6 | 1.1 | Yes, in a container |
| Debian 12 (bookworm) | 4.8 | 1.2 | Yes, in a container |
| Ubuntu 24.04 LTS (noble) | 4.14 | 1.5 | Yes, in a container and on a real desktop (Zorin OS 18) |
| Debian 13 (trixie) | 4.18 | 1.7 | Yes, in a container |
| Ubuntu 26.04 LTS (resolute) | 4.22 | 1.9 | Yes, in a container |

Distributions built on these inherit the result but have not been tested themselves:

| Based on | Distributions |
|---|---|
| Ubuntu 22.04 | Zorin OS 17, Linux Mint 21, Pop!_OS 22.04, elementary OS 7 |
| Ubuntu 24.04 | Zorin OS 18, Linux Mint 22, Pop!_OS 24.04, elementary OS 8 |
| Debian 12 / 13 | LMDE 6 / 7, MX Linux 23 / 25 |

The package is built for 64-bit Intel/AMD (amd64).

### What "tested in a container" means

For each release, CI starts from the official clean image, installs the `.deb` with `apt`, then:

1. runs `vantage --text` to confirm the program starts and reads the system;
2. renders two pages to PNG on a virtual display, in both themes and at a narrow and a wide size;
3. runs the sidebar navigation self-test.

That proves the package installs, its dependencies resolve, every library call exists on that
release, and the interface draws. It does **not** exercise a real desktop session: window
manager behaviour, real Docker and systemd data, and mouse input are only verified on the one
real desktop listed above.

## Not supported

| Release | Why |
|---|---|
| Ubuntu 20.04, Debian 11 | They ship no libadwaita (and Ubuntu 20.04 no GTK 4). Both are past end of life. |
| Anything older | Same. |

Supporting these would mean bundling GTK and libadwaita with the application, roughly a
hundredfold increase in download size, for systems that no longer receive security updates.

## How the support range was decided

Vantage Monitor 0.1 required GTK 4.14 and libadwaita 1.5, which excluded Ubuntu 22.04 and Debian 12.
Before 0.2 that requirement was reviewed against three questions.

**1. Are those releases still in use and still maintained?** (checked December 2026)

| Release | Maintenance status | Source |
|---|---|---|
| Ubuntu 22.04 | Standard support until May 2027, then Ubuntu Pro until 2032 | [Ubuntu release cycle](https://ubuntu.com/about/release-cycle) |
| Debian 12 | Moved to the LTS team in July 2026, supported until 30 June 2028 | [Debian announcement](https://www.debian.org/News/2026/20260712) |
| Debian 11 | End of life 31 August 2026 | [Debian announcement](https://www.debian.org/News/2026/20260831) |

On usage, the only public per-release numbers found were from an Ubuntu archive mirror, where
22.04 was still the largest single release in 2026 at roughly 40% of connecting machines, ahead
of 24.04. That mirror serves mostly servers, so it overstates desktops, but it shows 22.04 is far
from gone. Several popular desktop distributions (Zorin OS 17, Linux Mint 21) are built on it.

**2. What do they ship?** From the distributions' own package indexes
([Ubuntu](https://people.canonical.com/~ubuntu-archive/madison.cgi?package=libadwaita-1&text=on),
[Debian](https://qa.debian.org/madison.php?package=libadwaita-1&text=on)): the versions in the
table at the top of this page.

**3. What did Vantage Monitor actually need from the newer libraries?** Eight things, all conveniences:

| Newer API | Needs | Replaced with |
|---|---|---|
| `AdwBreakpoint` | libadwaita 1.4 | A zero-height strip that reports the window width, and four layouts chosen from it |
| `AdwOverlaySplitView` | libadwaita 1.4 | `AdwFlap` |
| `AdwToolbarView` | libadwaita 1.4 | A vertical box |
| `AdwAlertDialog`, `AdwDialog` | libadwaita 1.5 | Small modal windows built from basic widgets |
| `AdwAboutDialog` | libadwaita 1.5 | `GtkAboutDialog` |
| `GtkCssProvider.load_from_string` | GTK 4.12 | `load_from_data` |
| `GtkWidget.get_color` | GTK 4.10 | The style context's colour |
| `GtkSearchEntry` placeholder | GTK 4.10 | A plain entry with a search icon |

None of them is essential, so the decision was to **lower the one codebase to GTK 4.6 and
libadwaita 1.1** rather than keep two versions. The replacements live in
[`src/compat.rs`](../src/compat.rs). One package now serves every supported release.

## How it is kept working

- **Compile-time floor.** `Cargo.toml` enables only the `v4_6` and `v1_1` feature levels of the
  GTK and libadwaita bindings. Code that calls anything newer does not compile.
- **Built on the oldest release.** The release binary is built in an Ubuntu 22.04 container
  ([`packaging/Dockerfile.build`](../packaging/Dockerfile.build)), so it links against the oldest
  glibc (2.35), GTK and libadwaita it must run with.
- **Installed on every release.** CI runs [`scripts/test-distro.sh`](../scripts/test-distro.sh)
  against all five images on every change.

To run the same checks yourself (needs Docker):

```bash
./scripts/build-release.sh
```

```bash
./scripts/test-distro.sh ubuntu:22.04
```

Screenshots from the run are written to `dist/test/`.

## Other distributions

Fedora, Arch, openSUSE and others should work wherever GTK 4.6 and libadwaita 1.1 or newer are
available, by building from source. Nobody has tested or packaged them yet; reports and
packaging contributions are welcome.
