# Scheduling the model sync

`omega-auto-services once` performs one probe/sync pass: it reads the live
provider catalogs, keeps only what each family is allowed to serve (NVIDIA's
free endpoint, Token Harbor's `:free` models), probes health, then rewrites the
Crush allowlists and the pi and Zed configs. Run it on a schedule so new models
appear without manual work.

Credentials are discovered from `<FAMILY>_AGENT_<N>` environment variables.
Because schedulers do not inherit an interactive shell, the binary also reads
those variables from `~/.zshrc`/`~/.zshenv`/`~/.bashrc` (parsed, never
executed); on Windows use `setx` or `OMEGA_KEYS_FILE`.

The examples here use 30-minute intervals; a healthy model is only re-probed
after `OMEGA_HEALTHY_RECHECK_SECONDS` (default 1h), so the schedule is cheap.

## Configure first

```sh
omega-auto-services config init      # write ~/.config/omega/settings.json
omega-auto-services config show      # effective values (defaults + file + env)
omega-auto-services config set autoservices.interval 10m
```

The daemon re-reads the file while running, so most changes need no restart.

## Install as a service (admin/root)

```sh
sudo omega-auto-services install --dry-run   # inspect the plan first
sudo omega-auto-services install             # systemd/launchd/sc.exe service + sync timer
sudo omega-auto-services install --user      # per-user service, no root (Linux/macOS)
sudo omega-auto-services uninstall
```

On Windows run the same command from an elevated shell (Administrator).

## Self-update

```sh
omega-auto-services config set update.manifest_url \
  https://github.com/<owner>/<repo>/releases/latest/download/latest.json
omega-auto-services update check    # is a newer release out?
omega-auto-services update apply --restart
```

Tag a release (`git tag v1.2.3 && git push --tags`): the release workflow builds
every platform plus `latest.json`, and installed daemons pick the update up on
their next check without interrupting a running cycle.

## Linux (systemd user units)

```sh
mkdir -p ~/.config/systemd/user
cp deploy/systemd/*.service deploy/systemd/*.timer ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now omega-auto-services.service   # media fix
systemctl --user enable --now omega-model-sync.timer        # probing
```

## macOS (launchd)

```sh
cp deploy/launchd/com.omega.model-sync.plist ~/Library/LaunchAgents/
launchctl load ~/Library/LaunchAgents/com.omega.model-sync.plist
```

The media-fix daemon can run the same way with a plist whose arguments are
`run`; omit `OMEGA_PROBING_ENABLED=false` only if you want it probing too.

## Windows (Task Scheduler)

```powershell
setx NVIDIA_AGENT_1 "nvapi-..."
setx TOKENHARBOR_AGENT_1 "thk_live_..."
powershell -ExecutionPolicy Bypass -File deploy/windows/model-sync-task.ps1
```

Zed on Windows stores settings in `%APPDATA%\Zed\settings.json`; the writer
resolves that automatically.
