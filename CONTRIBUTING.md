# Contributing to Vantage Monitor

Thank you for considering a contribution. Bug reports, testing on other distributions, and code
are all welcome.

## Reporting a bug

[Open an issue](https://github.com/mayank-sarathe/vantage-monitor/issues) and include:

- your distribution and version, desktop, and whether you use Wayland or X11
- the output of `dpkg -s libgtk-4-1 libadwaita-1-0 | grep Version`
- what you did, what you expected, and what happened
- a screenshot if it is a visual problem. **Check it for private project names first.**

## Building for development

See [docs/INSTALL.md](docs/INSTALL.md) for dependencies, then:

```bash
make
make test
```

```bash
./target/release/vantage
```

Vantage Monitor is single-instance, so quit a running copy before starting your build.

Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) first; it explains where things live.

## Before you open a pull request

- The build has no warnings.
- Use only APIs available in **GTK 4.6 and libadwaita 1.1**. `Cargo.toml` enforces this: newer
  calls do not compile. If you need something newer, add a stand-in to `src/compat.rs`.
- If you have Docker, run `./scripts/build-release.sh` and `./scripts/test-distro.sh ubuntu:22.04`.
- Check the layout at the breakpoint boundaries. Each PNG must be exactly the width asked for:

  ```bash
  for w in 620 1061 1281 1701; do ./target/release/vantage --page overview --size ${w}x800 --screenshot /tmp/v-$w.png; file /tmp/v-$w.png; done
  ```

- Check both themes (`--theme light`, `--theme dark`).
- If you touched the sidebar, run `VANTAGE_NAVTEST=1 ./target/release/vantage --screenshot /tmp/nav.png`.
- Anything that stops, starts or changes something on the system must ask the user first.
- Keep it rootless. Do not add a privileged helper or a background daemon without discussing it in an issue.

## Code style

- Match the style of the surrounding code, and do not reformat code you are not changing.
- Comments explain why, not what.
- User-facing text is plain English with no jargon where a plain word exists.

## AI-assisted contributions

This project itself was built with AI assistance, and AI-assisted pull requests are accepted.
Say so in the pull request, and make sure you understand and have run the code you submit.

## License

By contributing you agree that your contribution is licensed under GPL-3.0-or-later.
