# Security

## What Vantage Monitor can do

- It runs as your user, never as root, and makes no network connections.
- It can send signals to your own processes.
- If you are in the `docker` group, it can start, stop, restart and kill your containers.
- It can ask polkit (`pkexec`) to stop or disable a systemd service. The system shows its own
  password dialog; Vantage Monitor never handles the password.
- It writes only to `~/.config/vantage` and `~/.local/state/vantage`.

## Security notices

### 2026-12-18: apt repository signing key replaced

The first signing key for the apt repository (fingerprint
`8586 0325 F05C F837 A8F1  E1B7 D7BE 5B9D 92C5 36B5`) was accidentally committed to this public
repository inside a backup archive. It was in the current code for about ten minutes before
being removed, and the commit was then erased from the branch history.

Because it may have been copied in that time, the key is treated as compromised:

- It was revoked the same day and is no longer used to sign anything.
- The repository is now signed with a new key, fingerprint
  `46D6 252B 1D3A AB16 5A1D  37BF 2ED9 722A C277 1F19`.
- Versions 0.1.0 and 0.1.1 were built before the leak and are unaffected.

**If you added the apt repository before this date**, replace the key by running the key
download command from the [install instructions](docs/INSTALL.md#from-the-apt-repository-recommended)
again. Until you do, `apt update` reports a signature error for this repository, which is the
correct, safe behaviour.

No package was signed by anyone else with the old key as far as is known.

## Reporting a vulnerability

Please do not open a public issue for a security problem. Use GitHub's private reporting:
**Security → Report a vulnerability** on the
[repository page](https://github.com/mayank-sarathe/vantage-monitor/security/advisories/new).

Include the version (`Menu → About Vantage Monitor`), your distribution, and steps to reproduce.

Only the latest release is supported.
