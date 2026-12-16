# Omega Setup Guide — everything you need to be up and running

This is the operator's manual: install the service, understand where each piece
runs, name your credentials correctly, and know exactly which client talks to
which endpoint. Read the first two sections before touching anything.

## 1. The one rule that prevents most problems — credential naming

The tool discovers accounts **only** through environment variables that follow
this exact pattern:

```
<FAMILY>_AGENT_<N>
```

- `FAMILY` is the provider family prefix, uppercase. Current families:

  | Family prefix | Provider | Key prefix | Base URL |
  |---|---|---|---|
  | `NVIDIA` | NVIDIA NIM (integrate) | `nvapi-` | `https://integrate.api.nvidia.com/v1` |
  | `TOKENHARBOR` | Token Harbor | `thk_` | `https://tokenharbor.ai/v1` |
  | `HMS` | 100milionseek | `hms-` | `https://100milionseek.top/v1` |
  | `COARENA` | Coarena | `coa_` | `https://coarena.ai/api/v1` |

- `N` is a 1-based account number (1..99). Gaps are allowed and preserved:
  accounts 1, 3, 7 become provider ids `nvidia1`, `nvidia3`, `nvidia7`.

Examples:

```sh
export NVIDIA_AGENT_1="nvapi-..."      # 1st NVIDIA account  -> provider id nvidia1
export NVIDIA_AGENT_2="nvapi-..."      # 2nd NVIDIA account  -> provider id nvidia2
export TOKENHARBOR_AGENT_5="thk_..."   # 5th Token Harbor    -> provider id tokenharbor5
export HMS_AGENT_1="hms-..."           # provider id hms1
export COARENA_AGENT_3="coa_..."       # provider id coarena3
```

Rules the discovery enforces (a broken account is skipped with a warning and
never breaks the working ones):

- **Correct prefix**: a key whose prefix does not match its family is skipped
  (`nvapi-` for NVIDIA, `thk_` for Token Harbor, `hms-` for HMS, `coa_` for
  Coarena). A wrong-family key is the #1 cause of "401" sessions: NVIDIA
  answers any credential that is not an `nvapi-` key with
  `401 Invalid JWT serialization: Missing dot delimiter(s)`.
- **No whitespace, no duplicates**, no empty values, no whitespace inside the
  key. A quoted value (`export NVIDIA_AGENT_1='nvapi-...'`) is accepted.
- **Unique names**: two accounts never share a variable, and one key never
  appears under two families (the second is skipped as a duplicate).
- **Put them in your shell rc file** (`~/.zshrc` / `~/.bashrc` / `~/.zprofile`),
  not in the tool's settings file. A GUI-launched app does not read your shell
  rc, so the tool also *parses* those files for `<FAMILY>_AGENT_<N>` lines
  (never executes them). Where a client cannot read an environment variable at
  request time (Goose, Zed settings, the deepai-code agent), the writer copies
  the literal key into that client's own machine-local 0600 file.

To point a host without a shell profile at a key file:

```sh
export OMEGA_KEYS_FILE=/etc/omega/keys.env   # one KEY=VALUE per line
```

## 2. What runs where

```
 omega-auto-services (one binary, four roles)
 ├── run / once        probe daemon: keeps allowlists, limits, client configs current
 ├── bridge run        HTTP bridge on 127.0.0.1:8091 (OpenAI + Gemini + Anthropic
 │                     wire surfaces, account rotation, live limits)
 ├── bridge mcp        MCP server (stdio) — config switch: mcp.enabled
 ├── feed              model-feed key pool on :8090 (auth token required)
 ├── write-*           per-client config writers (no network)
 └── config / update / install / token / project
 media-mcp             the MCP server the clients that lack custom providers call
 api                   REST API on :8080 (needs OMEGA_API_KEYS)
 worker                background job processor
```

- The daemon is a **system service** (systemd/launchd/schtasks) that restarts
  itself if killed; the installation package installs it.
- Clients whose configs are generated: Crush, Codex CLI, Antigravity, Hermes,
  Goose, Zed, the deepai-code app's pi agent, and Claude Code. Every client
  that can use a custom provider gets one; clients that cannot (Antigravity
  App) get the bridge's MCP endpoint.

## 3. Install

```sh
cd omega
make build                # builds all four binaries to bin/
make dist VERSION=1.1.0   # cross-platform archives + latest.json + sha256
omega-auto-services install --dry-run       # prints exactly what would happen
omega-auto-services install                 # system service (root/systemd,
                                            # launchd or sc.exe per platform)
omega-auto-services install --user          # user-level service, no root
```

- Linux/macOS system installs need root (`sudo`); `--user` does not.
- Windows installs always need an elevated shell (services require it).
- The unit auto-starts on boot and restarts on failure after 5 s.

## 4. Self-update

`update.manifest_url` points at the release manifest (set once):

```sh
omega-auto-services config set update.manifest_url \
  https://github.com/collinsbartholomew/omega-agent-studio/releases/latest/download/latest.json
```

The release repository is public, so installations fetch the manifest
anonymously; no token is needed (one is only for private repositories).

The daemon checks on `update.check_interval` (default 6h), verifies the
archive's sha256 (always on unless you disable it), replaces the binary and
re-execs without dropping the lock; on Unix the same PID is reused. A failed
checksum aborts the update and the running binary stays untouched. Your
settings file, shell credentials and the generated client configs are never
overwritten by an update — only the binary and the built-in defaults change,
and a newly added setting appears with its default (run
`omega-auto-services config show` to see the effective document).

```sh
omega-auto-services update check | status | apply
```

## 5. The MCP server is optional

```sh
omega-auto-services config set mcp.enabled false
```

With `mcp.enabled=false`:

- no client writer registers an omega MCP entry (Claude, Antigravity, and any
  other client keep their own servers),
- `bridge mcp` and `media-mcp` refuse to start,
- the tool becomes **config population only**: providers, allowlists and
  limits are still maintained for every client that supports custom providers.

You can also scope which models the MCP surfaces expose:

```sh
omega-auto-services config set mcp.models.0 'nvidia/*'
omega-auto-services config set mcp.models.1 'coarena/gpt-6-luna'
```

A `family/*` entry admits that whole family; exact ids admit exactly that
model; an empty list admits everything.

## 6. Per-client model defaults and rotation

Each client can point at a different account and model (this is what makes
Codex → GPT-6 Luna, Antigravity → Gemini 4 and Hermes → Nemotron possible):

```sh
# Codex CLI -> coarena's gpt-6-luna
omega-auto-services config set clients.codex.model gpt-6-luna
# Antigravity CLI -> coarena's gemini-4-carbon
omega-auto-services config set clients.antigravity.model gemini-4-carbon
# Hermes CLI -> NVIDIA's nemotron-3-ultra
omega-auto-services config set clients.hermes.model nemotron-3-ultra-550b-a55b
```

Clients that cannot rotate keys natively (Codex, Claude Code, Antigravity CLI,
Hermes) are pointed at the bridge, which rotates the account keys on 429/402/
403/5xx and relays the provider's Retry-After; a provider answering 503
"service is busy" is retried once after its own hint before the turn fails.
The bridge picks the account that can actually serve the model, the tier
(pro/free) and the remaining allowance; models the account cannot serve are
filtered out of the bridge catalog.

### The routing toggle: bridge (default) or direct

Every client has a `rotation` setting with two values:

- `bridge` (the default, and the value an unset setting means) — the client
  registers one provider per family against the local bridge
  (`http://127.0.0.1:8091/v1`) with one credential, and the bridge rotates
  the account keys on limit reached. No client needs a provider key in its
  own environment, which is what makes a GUI-launched client work.
- `direct` — the client registers one provider per *account* against the
  family's own endpoint with that account's key spread across the client's
  picker. This is the option to keep when the accounts are meant to be used
  one at a time (a key with its own quota, a manual swap, a client that
  cannot reach the bridge). An account the daemon has benched drops out of
  the client's list on the next sync, so the spread keeps rotating.

```sh
# Crush talks to the families through the bridge (default)
omega-auto-services config set clients.crush.rotation bridge
# Crush talks to each account directly, keys spread across its picker
omega-auto-services config set clients.crush.rotation direct
# The same toggle exists for codex, hermes, antigravity, goose, deepai_code
# and zed (clients.<name>.rotation, and autoservices.zed.rotation for Zed).
```

In bridge mode the bridge also carries the credential: a literal in a 0600
file for the clients that take one (Crush rc, Zed settings, pi auth.json,
Hermes .env, Claude settings), or the OMEGA_BRIDGE_AUTH_TOKEN variable for
the clients that only read one (goose's api_key_env, Codex's env_key),
which the daemon exports into the shell rc files those clients launch from.
No client config runs a subprocess to obtain a credential.

### The connection is warmed before the turn

The first request to a slow model can outlast a cold connection's patience,
which used to surface as a 503 "timeout awaiting response headers" on a model
that answered every later turn. The bridge now establishes the connection
first: one minimal request per account, sent in parallel across every account
that can serve the model, on its own budget so a client that cancels does not
kill the next turn's warmup. The work is paid once per model (a turn that
reaches the provider marks the connection warm), and a family with no warmup
route is left alone instead of being waited for repeatedly.

The timeouts that go with it: 300s for the upstream's first byte and five
minutes for a non-streaming turn, because a reasoning model thinking for
minutes is not an error.

### An overload spreads across the accounts

An account answering 503/502/504 is a queue depth, not a broken key, so it is
stood down for seconds rather than the whole cooldown and returns to the
rotation almost immediately. Only a real limit (429/402/403) benches for its
Retry-After. When every account answers the same way, the client is told what
the provider said with the widest Retry-After across the rotation, so an
overload reads as a recoverable 503 instead of a synthetic 429 over it.

### Checking a client config the way the client does

`go test ./internal/autosvc/ -run TestConformance` loads every generated
config with the software that reads it: the real Crush and goose binaries when
they are installed, and each project's own published config contract for the
rest (the config files are vendored under `tests/clientconf/` with their
sources in `SOURCES.md`). Set `OMEGA_CONFORMANCE_BRIDGE_LIVE` and
`OMEGA_CONFORMANCE_BRIDGE_TOKEN` to also authenticate a turn through the
bridge, and `OMEGA_CONFORMANCE_CLAUDE_MODEL` to run the full Claude Code
binary against a model id its registry accepts.

Provider-specific behaviour is handled per family, not guessed: chat families
(NVIDIA, HMS, DeepInfra-style gateways) are probed on /chat/completions, a
family that implements /v1/responses natively keeps it (Coarena, Token
Harbor), and media families use their genai routes. Contact the bridge on
`127.0.0.1:8091` with `bridge.auth_token` as the bearer credential.

## 7. Everyday operation

```sh
omega-auto-services status            # last cycle per provider
omega-auto-services config show       # effective config (secrets redacted)
omega-auto-services config set <path> <value>
omega-auto-services project scan      # writes a config for every agent workspace
omega-auto-services write-rc          # regenerate allowlists from state
```

Troubleshooting, per-client details and the full settings reference live in
`docs/user/01..09` and `docs/CONTEXT-MANAGEMENT.md`. The mechanical cause of
the two classic 401s is in section 1: a wrong-family key is the reason.
### Windows: a setup, not an unpack

The Windows archive carries `omega-setup.exe` alongside the four binaries.
Double-clicking it shows the administrator prompt a normal application setup
shows; the elevated setup then copies the binaries into `C:\Program Files\Omega`,
registers the `omega-auto-services` service with restart-on-failure, creates
the 30-minute model-sync scheduled task, and adds Omega to Add/Remove
Programs with a working uninstall entry. Removing it from Add/Remove Programs
stops and deletes the service and the task and removes the files.

    omega-setup.exe                  # double-click (or run from an elevated shell)
    omega-setup.exe --dry-run       # print exactly what it would do
    omega-setup.exe uninstall       # the same flow in reverse

Every other platform is unchanged: `sudo omega-auto-services install` (or
`--user` for a per-user service).
