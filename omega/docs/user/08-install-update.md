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

Root/Administrator is enforced for system installs; `--dry-run` works without.
The unit defaults to `OMEGA_PROBING_ENABLED=false` (media fix only) with the
30-minute sync timer doing the probing.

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
  `omega-auto-services_<version>_<os>_<arch>.tar.gz|.zip`, per-file `.sha256`
  and `latest.json`.
- Publish: pushing a `v*` tag runs `.github/workflows/release.yml`, which builds
  every platform and attaches the artifacts.
- Enable: `omega-auto-services config set update.manifest_url https://github.com/<owner>/<repo>/releases/latest/download/latest.json`
- Control: `update check`, `update apply [--restart]`, `update status`.
- Safety: checksum required (disable only deliberately), previous binary kept,
  daemon checks between cycles only so a probe pass is never interrupted, and a
  failed update keeps the running version.

## Versioning

`omega-auto-services version` prints `1.2.3 (commit, build-date) platform`.
`latest.json` schema:

```json
{
  "version": "1.2.3",
  "published_at": "…",
  "notes": "…",
  "platforms": {
    "linux-amd64": {"name": "omega-auto-services_1.2.3_linux_amd64.tar.gz", "sha256": "…", "size": 123}
  }
}
```
