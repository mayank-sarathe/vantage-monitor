# Security

## What Vantage can do

- It runs as your user, never as root, and makes no network connections.
- It can send signals to your own processes.
- If you are in the `docker` group, it can start, stop, restart and kill your containers.
- It can ask polkit (`pkexec`) to stop or disable a systemd service. The system shows its own
  password dialog; Vantage never handles the password.
- It writes only to `~/.config/vantage` and `~/.local/state/vantage`.

## Reporting a vulnerability

Please do not open a public issue for a security problem. Use GitHub's private reporting:
**Security → Report a vulnerability** on the
[repository page](https://github.com/mayank-sarathe/vantage-monitor/security/advisories/new).

Include the version (`Menu → About Vantage`), your distribution, and steps to reproduce.

Only the latest release is supported.
