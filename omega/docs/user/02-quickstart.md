# 2. Quickstart (five minutes)

## 1. Put credentials in the shell profile

```sh
# ~/.zshrc — one line per account, numbers may have gaps
export NVIDIA_AGENT_1=nvapi-...
export TOKENHARBOR_AGENT_1=thk_live_...
export TOKENHARBOR_AGENT_2=thk_live_...
# optional client-facing aliases (same values)
export NVIDIA_API_KEY="$NVIDIA_AGENT_1"
export TOKENHARBOR_API_KEY="$TOKENHARBOR_AGENT_1"
```

Open a new shell (the daemon also parses `~/.zshrc` directly, so services work
without re-login).

## 2. Generate the settings file

```sh
omega-auto-services config init          # ~/.config/omega/settings.json
omega-auto-services config show | less   # every knob with the effective value
```

Defaults are safe: probing on, free models only, live limits on, bridge off.

## 3. Run one sync pass

```sh
omega-auto-services once
omega-auto-services status
```

This fetches every account's catalog, probes tiers and health, and writes the
client configs.

## 4. Verify

```sh
crush models | grep tokenharbor            # lists the curated free models
crush run -m tokenharbor5/mimo-v2.5:free "say ok"
omega-auto-services write-codex            # if Codex is installed
omega-auto-services config get providers.models
```

If a client has no custom-provider support (Antigravity App/IDE), run the bridge
and register its MCP server — see [04-clients.md](04-clients.md) and
[05-bridge.md](05-bridge.md).

## 5. Run it for real

```sh
sudo omega-auto-services install --dry-run   # inspect the plan
sudo omega-auto-services install             # system service + sync timer
# or per-user:
omega-auto-services install --user
```

Everything after this is optional tuning: see
[07-configuration.md](07-configuration.md).
