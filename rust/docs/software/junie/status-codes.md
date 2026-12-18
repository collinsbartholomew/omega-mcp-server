# Junie — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Junie has two surfaces, and both are covered because both
are first-party published artefacts:

1. **The Junie CLI** — the docs at junie.jetbrains.com/docs publish the complete
   flag, environment-variable, configuration, MCP, and custom-model reference, but
   **no exit-code table**. The launcher/installer, however, **is** open source at
   github.com/JetBrains/junie, and its shell script contains the only published
   exit statuses (exit 0/1/130 with their messages). Those are listed as
   installer/shim statuses, clearly labelled.
2. **The plugin product (Junie in JetBrains IDEs, Air, AI Assistant)** — account-gated
   and closed; only its documented behaviours are recorded.

Everything else in this table is the status **state** Junie surfaces rather than an
integer: MCP server statuses, sandbox states, model-profile validation failures, and
per-field configuration rejections. The mobile/web surfaces are noted as not
established.

Evidence: junie.jetbrains.com/docs/{parameters,environment-variables,byok,
custom-llm-models,junie-cli-mcp-configuration,junie-cli,junie-cli-configuration,
junie-headless,junie-cli-worktrees}.html — all public, re-vendored on 2026-12-17 into
`rust/configs/fixtures/junie/` (whole-page text extracts, sha256 per file; page footers
on that fetch read 15 December 2026, a revision after the 2026-12-14 read's 09 December
2026), and github.com/JetBrains/junie `install.sh` at commit
`cf897aed0b3d376e6905851a3cdefe4e6106eda6` (2026-12-13 02:01:54 +0000), a public
repository — the `~/research/junie.git` clone the 2026-12-14 audit kept is gone from that
disk, so the `install.sh` rows are cited by their shell symbols (functions and case
branches) rather than by line numbers, which had already drifted.

## Installer / shim exit statuses (open source, `install.sh`)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | `--help|-h` prints usage and exits 0. | Info | — | JetBrains/junie @ `cf897aed` — `install.sh` (`usage()`; the `--help\|-h) usage; exit 0 ;;` case) |
| `0` | Shim subcommands succeed: `--shim-version` prints `junie-shim 1.0.0`; `--list-versions` prints the installed versions; `--switch-version=<v>` prints `Switched to version <v>` after relinking `current`. | Info | — | JetBrains/junie @ `cf897aed` — `install.sh` (`handle_shim_commands`: `--shim-version`, `--list-versions`, `--switch-version=*`) |
| `1` | `Unknown option: $1` | Error | Remove the flag. | JetBrains/junie @ `cf897aed` — `install.sh` (`usage()` parse loop: `Unknown option: $1`, then `usage >&2`, exit 1) |
| `1` | `'ditto' is required to install Junie on macOS, but it was not found in PATH.` (+ the `ships with macOS at /usr/bin/ditto` hint) | Error | Fix PATH. | JetBrains/junie @ `cf897aed` — `install.sh` (`require_extractor()`: ditto) |
| `1` | `'unzip' is required to install Junie, but it was not found in PATH.` (+ a per-distro install hint for apt-get/dnf/yum/apk/pacman/zypper) | Error | Install unzip. | JetBrains/junie @ `cf897aed` — `install.sh` (`require_extractor()`: unzip, with the per-distro hints) |
| `1` | `No release found for platform: $PLATFORM` | Error | Use a supported OS/arch. | JetBrains/junie @ `cf897aed` — `install.sh` (`fetch_latest_version()`: `No release found for platform`) |
| `1` | `Failed to parse version info` | Error | Retry. | JetBrains/junie @ `cf897aed` — `install.sh` (`fetch_latest_version()`: `Failed to parse version info`) |
| `1` | `Unsupported OS: $OS` / `Unsupported architecture: $ARCH` | Error | Use a supported platform. | JetBrains/junie @ `cf897aed` — `install.sh` (the platform case statements: `Unsupported OS`, `Unsupported architecture`) |
| `1` | `The local model setup did not complete.` (+ `Junie itself is installed and ready to use -- run: junie`, and how to retry) | Error | Retry the local-model installer. | JetBrains/junie @ `cf897aed` — `install.sh` (`install_local_model()` failure branch) |
| `1` | `Error: No version found. Please reinstall Junie.` (+ the install command) | Error | Reinstall. | JetBrains/junie @ `cf897aed` — `install.sh` (`resolve_version()`: `Error: No version found. Please reinstall Junie.`) |
| `1` | `Error: Version $version not found in $VERSIONS_DIR` (+ `Available versions:` listing) | Error | Pick an installed version. | JetBrains/junie @ `cf897aed` — `install.sh` (`resolve_version()`: `Version $version not found in $VERSIONS_DIR`) |
| `1` | `Error: Version $new_version not found` (`--switch-version=*`) | Error | Use an installed version. | JetBrains/junie @ `cf897aed` — `install.sh` (`handle_shim_commands` case `--switch-version=*`) |
| `1` | `Error: Unknown channel '$channel' (known: $KNOWN_CHANNELS)` | Error | Pick a known channel. | JetBrains/junie @ `cf897aed` — `install.sh` (channel-switch case: `Unknown channel`) |
| `1` | `Error: 'curl' is required to switch channels` | Error | Install curl. | JetBrains/junie @ `cf897aed` — `install.sh` (channel-switch case: `'curl' is required`) |
| `1` | `Error: Failed to install '$channel' build` | Error | Retry; the default channel is untouched. | JetBrains/junie @ `cf897aed` — `install.sh` (channel-switch case: `Failed to install '$channel' build`) |
| `1` | `Error: Channel installer did not report a version` / `Error: Channel build $CHANNEL_VERSION not found after install` | Error | Retry. | JetBrains/junie @ `cf897aed` — `install.sh` (channel-switch case: installer-reported-version checks) |
| `1` | `Error: Binary not found or not executable for $REQUESTED_CHANNEL version $CHANNEL_VERSION` (and the same for a plain `version $version`) | Error | Reinstall that build. | JetBrains/junie @ `cf897aed` — `install.sh` (channel-switch + version resolution: `Binary not found or not executable`) |
| `130` | `trap "rm -rf \"$staging\" \"$old_dir\"; trap - INT TERM; exit 130" INT TERM` — Ctrl-C/SIGTERM during the update swap; the staging and old directories are removed. | Warning (interrupted) | Retry the update. | JetBrains/junie @ `cf897aed` — `install.sh` (`apply_pending_update()`: the INT/TERM trap, exit 130) |
| `0` (with warnings on stdout) | Extraction failures during an update print `extract: FAIL (unzip exit non-zero)` / `(ditto exit non-zero)` / `(tar exit non-zero)`, and error lines like `Error: Failed to extract $zip_path; preserving update for retry`, `Error: Failed to move existing version aside`, `Error: Failed to install new version into $VERSIONS_DIR/$version`, `Error: Version $version not found` — the doc pages say the CLI keeps the old version and retries rather than failing the launch. | Warning | Check stdout; the launch still proceeds. | JetBrains/junie @ `cf897aed` — `install.sh` (`apply_pending_update()`: extraction/swap failure branches) |

## MCP server statuses (documented state machine)

`/mcp` lists, per server: name, installation scope (project or user), and status.

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `Active` | Connected and usable. | Info | — | junie.jetbrains.com/docs/rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt ("Server status (Starting/Active/Inactive/Disabled/Failed/Authorization required/Approval required)") |
| `Starting` | Being launched. | Info | Wait. | same |
| `Inactive` | "correctly configured and enabled but is not currently running" | Warning | → Reconnect. | same#list-configured-mcp-servers |
| `Disabled` | Explicitly disabled (config retained). | Info | → Enable. | same |
| `Failed` | "an error occurred while attempting to connect to the server, the server cannot be started or crashes while running. This could be due to invalid configuration, authentication failure, missing dependencies, or server's runtime crash." | Error | Fix the cause, then → Reconnect. | same |
| `Authorization required` | Remote server needs OAuth. | Warning | → Authorize (browser) or `/mcp authorize [<server>]` in ACP. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt (OAuth authorization) |
| `Approval required` | Project-scope servers Junie added during a chat, or newly added/modified server commands after `git pull` or in an unapproved branch worktree. | Warning | Review the command or URL, then → Approve. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt (Reconnect to an MCP server) |

## Documented configuration/validation failures (not exit codes)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| missing env var in a model profile | "If a referenced environment variable is not set, the profile fails to load and Junie reports an error identifying the missing variable." | Error | Set the variable or replace the reference. | rust/configs/fixtures/junie/custom-llm-models.txt#environment-variables |
| bad `defaultEffort` | "When set, it must match an entry in that role's resolved `efforts` list, or the profile fails validation on load." | Error | Fix `efforts`/`defaultEffort`. | rust/configs/fixtures/junie/custom-llm-models.txt#reasoning-effort |
| bad `efforts` list | "The list must be non-empty and contain no blank names." | Error | Provide a valid list. | rust/configs/fixtures/junie/custom-llm-models.txt#top-level-parameters |
| MCP `timeout` out of range | Default is **60 seconds**; "The value must be between `1000` (1 second) and `3600000` (1 hour). Values outside this range are ignored, a warning is logged, and the 60-second default is used. Note that the value is in milliseconds, not seconds: `"timeout": 60` is rejected instead of being treated as one minute." | Warning | Use milliseconds. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt#request-timeout |
| MCP `oauth.callbackPort` invalid | Values outside `1`–`65535` are "ignored, a warning is logged, and Junie uses the default port range" (`62345`–`62364`). | Warning | Use a valid port. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt (OAuth callback port) |
| MCP OAuth port conflict | "If the specified `callbackPort` is already in use, OAuth authorization fails immediately with the port and bind error instead of falling back to `62345`–`62364`." | Error | Free the port or unset `callbackPort`. | same |
| hosted-callback + custom port | "combining `useHostedCallback = true` with a port outside `62345`–`62364` fails OAuth before launching the browser". A custom port without `clientId` also skips CIMD discovery and falls back to Dynamic Client Registration. | Error | Set `clientId`, or use the default range. | same |
| `--effort` unsupported | "Fails with an error listing the model's supported efforts if the value is unsupported or blank. Requires `--model`, `JUNIE_MODEL`, `--agent`, or `JUNIE_AGENT`." | Error | Use a listed effort. | rust/configs/fixtures/junie/parameters.txt (`--effort`) |
| sandbox activation failure | "Enabling sandbox mode validates the runtime and policy; a failed activation leaves sandbox mode off." ACP errors "explain runtime, policy, or verification failures and include recovery instructions". "After failed activation or restoration, terminal execution remains blocked until verification succeeds or you explicitly opt out with `/sandbox off` or the Off configuration option." | Error | Repair and re-enable, or `/sandbox off`. | rust/configs/fixtures/junie/junie-cli.txt (Sandbox mode) |
| sandbox runtime missing | "If `srt` is missing or the platform is unsupported, enabling the sandbox fails with an actionable error instead of running unprotected." | Error | Install `srt` (or set `JUNIE_SRT_PATH`). | same |
| sandbox restore failure | "If restoring a saved session's sandbox mode fails, the TUI shows an error at startup with the diagnostic: run `/sandbox` to retry or choose Continue without sandboxing." | Error | Retry or opt out. | same |
| blocked prompt | "A prompt sent while execution is blocked fails with a message that lists the TUI and ACP recovery commands." | Error | Follow the listed commands. | same |
| `auth` command failure | The model-profile `auth` command "trims standard output and fails the request without logging token text on non-zero exit codes, timeouts, empty output, or invalid HTTP header values." | Error | Fix the command / raise `timeoutMs`. | rust/configs/fixtures/junie/custom-llm-models.txt#command-based-authentication |
| keymap validation | "Malformed JSON, unknown contexts, unknown action names, invalid key specs, duplicate bindings within the same context and file, missing preset IDs, or attempts to unbind required actions (`global.quit`, `input.submit`) never crash Junie CLI: valid defaults remain active and concise startup warnings are surfaced." | Warning | Read the startup warnings. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Syntax, conflicts and validation) |
| customizations.json | "Unknown keys or entries with incompatible value types are ignored with a warning in the logs." | Warning | Remove the bad key. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Customizations JSON) |
| sandbox monitoring warning | "Missing `strace`, restricted tracing, or an incomplete trace produces a monitoring warning; sandbox protection remains active." | Warning | Install strace, re-enable `/sandbox`. | rust/configs/fixtures/junie/junie-cli.txt (Sandbox mode) |
| project trust notice | Non-interactive launches "keep the project untrusted and isolate `<project-root>/.junie` (printing a notice to `stderr` in headless runs when `.junie` files are skipped)." | Warning | Pass `--trust-project` / `JUNIE_TRUST_PROJECT=true`. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Project trust) |
| trust marker failure | "If a marker still cannot be written and verified, the trust selection applies to the current run only, and Junie says so once so that you know it will ask again next launch." | Warning | Fix keychain/secret-service, or accept re-prompting. | same |
| restart requirement | "Restart requires the managed launcher. Direct binary or JAR runs stay open and show an error instead." | Error | Use the managed launcher. | rust/configs/fixtures/junie/junie-cli.txt (Quit the session) |
| `/channel` misuse | "passing `--channel` without `update` prints a warning and has no effect". | Warning | Use `junie update --channel=<name>`. | rust/configs/fixtures/junie/parameters.txt#managed-launcher-options |

## Not established

- **Junie publishes no exit-code table for the `junie` command itself** — no code for a
  successful task, a failed task, an auth failure, or a rejected prompt in headless
  mode. Only `-h/--help`-style zero exits and the installer's 0/1/130 are documented, so a
  routing port must treat the headless exit code as unverified.
- No HTTP status codes are published: Junie's LLM traffic goes directly from the CLI to the
  provider (BYOK) or to JetBrains' service (JetBrains Account / API key), and no gateway
  status table exists in the docs.
- The JetBrains IDE plugin, Air, and the web/mobile surfaces publish no status table.
- No live run of `junie` was performed from this host, and the installer was not executed;
  nothing above is an observation.

Cite the source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.