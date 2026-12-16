# 8. Installing as a service and self-updating

## Install / uninstall

```sh
sudo omega-auto-services install --dry-run     # prints the exact plan
sudo omega-auto-services install               # service + sync timer
sudo omega-auto-services install --user        # per-user service (no root)
sudo omega-auto-services uninstall
```

| Platform | What is installed | Commands used |
|---|---|---|
| Linux | systemd system unit + model-sync timer (`/etc/systemd/system`) | `systemctl daemon-reload`, `enable --now` |
| Linux `--user` | user units under `~/.config/systemd/user` | `systemctl --user …` |
| macOS | launchd daemon plists (`/Library/LaunchDaemons`) | `launchctl bootstrap system` |
| Windows (elevated) | `sc.exe` service + scheduled task | `sc.exe create/start/failure`, `schtasks` |
| Windows | service environment (HOME/USERPROFILE/XDG + probing flag) | `reg.exe add HKLM\...\Environment` |
| macOS | daemon plist carries `UserName` (system scope) + HOME/XDG env | `launchctl bootstrap system` |

Root/Administrator is enforced for system installs; `--dry-run` works without.
The unit defaults to `OMEGA_PROBING_ENABLED=false` (media fix only) with the
30-minute sync timer doing the probing. Every scheduler gets the identity it
needs: a systemd unit carries `User=`/`Environment=HOME=`, the launchd plists
carry `EnvironmentVariables` (and `UserName` in system scope), and the Windows
service reads its environment from its registry key - without them the daemon
finds the SYSTEM profile instead of your settings and keys. On Windows the sync
task runs `omega-sync.cmd`, a small wrapper that sets the same variables before
`once`, because `schtasks` cannot set a task's environment.

## Release artifacts and self-update

```mermaid
sequenceDiagram
  participant R as GitHub release
  participant D as Daemon
  R-->>D: latest.json (version, per-platform sha256)
  D->>D: compare (semver); newer?
  D->>R: download archive
  D->>D: verify sha256 (mandatory)
  D->>D: extract, snapshot <binary>.previous, atomic replace
  D->>D: re-exec (Unix syscall.Exec, Windows child+exit)
```

- Build: `make dist VERSION=1.2.3` → `dist/1.2.3/` with
  `omega_<version>_<os>_<arch>.tar.gz|.zip` (the archive is named `omega_…`,
  not `omega-auto-services_…` — Makefile `dist` target), per-file `.sha256`
  and `latest.json`.
- Publish: pushing a `v*` tag runs `.github/workflows/release.yml`, which builds
  every platform and attaches the artifacts.
- Packages: `make packages VERSION=1.2.3` → `.deb`, `.rpm`, Homebrew formula and
  `packages.sha256` in `dist/packages/`; the deb's postinst/prerm enable the
  service and the sync timer.
- Sign: `omega-auto-services update keygen` once, then
  `update sign <file> <private-key>` for every archive, `checksums.txt`,
  `latest.json` and package. A checksum alone cannot authenticate a release.
- Pin: `omega-auto-services config set update.public_key <the public half>` so
  the daemon verifies before it applies.
- Enable: `omega-auto-services config set update.manifest_url https://github.com/<owner>/<repo>/releases/latest/download/latest.json`
- Control: `update check`, `update apply [--restart]`, `update status`.
- Safety: checksum required (disable only deliberately), signature verified
  against the pinned key before anything is written, previous binary kept,
  daemon checks between cycles only so a probe pass is never interrupted, and a
  failed update keeps the running version.
- Verify by hand: `omega-auto-services update verify <downloaded file>
  [public-key-file]` answers with the same check `apply` performs, and needs no
  settings beyond the file you hand it.

## Versioning

`omega-auto-services version` prints `1.2.3 (commit, build-date) platform`.
`latest.json` schema:

```json
{
  "version": "1.2.3",
  "published_at": "…",
  "notes": "…",
  "platforms": {
    "linux-amd64": {"name": "omega_1.2.3_linux_amd64.tar.gz", "sha256": "…", "size": 123}
  }
}
```
