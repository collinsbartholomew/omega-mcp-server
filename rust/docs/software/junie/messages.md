# Junie — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the literal strings Junie's own published artefacts
contain — (a) the `install.sh` shim's `log_error`/`log`/`log_both`/`log_upgrade`
text from the open-source JetBrains/junie repository, and (b) every message the
docs quote verbatim. Doc prose that only describes a message is marked as a
paraphrase. Junie's docs are at junie.jetbrains.com/docs, re-vendored on 2026-12-17
into `rust/configs/fixtures/junie/` (page footer on that fetch: 15 December 2026;
the pages were revised after the 2026-12-14 read's 09 December 2026 footer); the
installer was read at commit
`cf897aed0b3d376e6905851a3cdefe4e6106eda6` of the public JetBrains/junie repository.

## Installer / shim messages (verbatim, from `install.sh`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| exit 1 | `ERROR: Unknown option: $1` then the usage block (`Usage: install.sh [--local-model]`) | An unsupported installer flag. | Drop the flag. | JetBrains/junie @ `cf897aed` — `install.sh` (`usage()`; the unknown-option branch) |
| exit 1 | `'ditto' is required to install Junie on macOS, but it was not found in PATH.` / `'ditto' ships with macOS at /usr/bin/ditto; ensure /usr/bin is on your PATH and re-run this installer.` | macOS extractor missing. | Fix PATH. | JetBrains/junie @ `cf897aed` — `install.sh` (`require_extractor()`: ditto) |
| exit 1 | `'unzip' is required to install Junie, but it was not found in PATH.` then exactly one of `Install it with: sudo apt-get update && sudo apt-get install -y unzip` / `sudo dnf install -y unzip` / `sudo yum install -y unzip` / `sudo apk add unzip` / `sudo pacman -S --noconfirm unzip` / `Install the 'unzip' package using your system package manager, then re-run this installer.` | Linux extractor missing, with a distro-specific hint. | Install unzip. | JetBrains/junie @ `cf897aed` — `install.sh` (`require_extractor()`: unzip, with the per-distro hints) |
| exit 1 | `No release found for platform: $PLATFORM` | No build for this OS/arch. | Use a supported platform. | JetBrains/junie @ `cf897aed` — `install.sh` (`fetch_latest_version()`: `No release found for platform`) |
| exit 1 | `Failed to parse version info` | The release JSON could not be read. | Retry. | JetBrains/junie @ `cf897aed` — `install.sh` (`fetch_latest_version()`: `Failed to parse version info`) |
| exit 1 | `The local model setup did not complete.` / `Junie itself is installed and ready to use -- run: junie` / `To try the local model again: curl -fsSL $LOCAL_MODEL_URL \| bash` | `--local-model` stage failed, but Junie is installed. | Retry the local-model installer. | JetBrains/junie @ `cf897aed` — `install.sh` (`install_local_model()` failure branch) |
| exit 1 | `Unsupported OS: $OS` · `Unsupported architecture: $ARCH` | Platform probe failure. | Use a supported platform. | JetBrains/junie @ `cf897aed` — `install.sh` (the platform case statements: `Unsupported OS`, `Unsupported architecture`) |
| exit 1 | `Error: No version found. Please reinstall Junie.` / `Run: curl -fsSL https://junie.jetbrains.com/install.sh \| bash` | The `current` symlink is missing or dangling. | Reinstall. | JetBrains/junie @ `cf897aed` — `install.sh` (`resolve_version()`: `Error: No version found. Please reinstall Junie.`) |
| exit 1 | `Error: Version $version not found in $VERSIONS_DIR` / `Available versions:` (then the `ls`, or `  (none)`) | The resolved version directory is gone. | Pick a listed version. | JetBrains/junie @ `cf897aed` — `install.sh` (`resolve_version()`: `Version $version not found in $VERSIONS_DIR`) |
| exit 0 | `junie-shim 1.0.0` | `--shim-version` output. | — | JetBrains/junie @ `cf897aed` — `install.sh` (`handle_shim_commands` case `--shim-version`) |
| exit 0 | `Installed versions:` then `  <version> (current)` or `  <version>` per build, `  (none)` when empty | `--list-versions` output. | — | JetBrains/junie @ `cf897aed` — `install.sh` (`handle_shim_commands` case `--list-versions`) |
| exit 1 | `Error: Version $new_version not found` | `--switch-version=<v>` with an unknown build. | Use an installed build. | JetBrains/junie @ `cf897aed` — `install.sh` (`handle_shim_commands` case `--switch-version=*`) |
| exit 0 | `Switched to version $new_version` | `--switch-version=<v>` succeeded. | — | JetBrains/junie @ `cf897aed` — `install.sh` (`handle_shim_commands` case `--switch-version=*`, success) |
| exit 1 | `Error: Unknown channel '$channel' (known: $KNOWN_CHANNELS)` | `--channel=<name>` with an unknown channel. | Use a known channel. | JetBrains/junie @ `cf897aed` — `install.sh` (channel-switch case: `Unknown channel`) |
| exit 1 | `Error: 'curl' is required to switch channels` | curl missing. | Install curl. | JetBrains/junie @ `cf897aed` — `install.sh` (channel-switch case: `'curl' is required`) |
| info | `Fetching '$channel' build $build...` / `Fetching latest '$channel' build...` | Channel switch in progress. | — | JetBrains/junie @ `cf897aed` — `install.sh` (channel-switch progress logs) |
| exit 1 | `Error: Failed to install '$channel' build` | The channel installer failed; the default channel is untouched. | Retry. | JetBrains/junie @ `cf897aed` — `install.sh` (channel-switch case: `Failed to install '$channel' build`) |
| exit 1 | `Error: Channel installer did not report a version` / `Error: Channel build $CHANNEL_VERSION not found after install` | One-shot install bookkeeping failure. | Retry. | JetBrains/junie @ `cf897aed` — `install.sh` (channel-switch case: installer-reported-version checks) |
| exit 1 | `Error: Binary not found or not executable for $REQUESTED_CHANNEL version $CHANNEL_VERSION` (and `… for version $version`) | The launched build's binary is missing/not executable. | Reinstall. | JetBrains/junie @ `cf897aed` — `install.sh` (channel-switch + version resolution: `Binary not found or not executable`) |
| exit 130 | (trap, no message) `trap "rm -rf \"$staging\" \"$old_dir\"; trap - INT TERM; exit 130" INT TERM` | Ctrl-C/SIGTERM during the update swap; staging and old dirs are removed. | Retry the update. | JetBrains/junie @ `cf897aed` — `install.sh` (`apply_pending_update()`: the INT/TERM trap, exit 130) |
| warning (update continues) | `extract: FAIL (unzip exit non-zero)` · `extract: FAIL (ditto exit non-zero)` · `extract: FAIL (tar exit non-zero)` | The release archive could not be extracted. | See the update log. | JetBrains/junie @ `cf897aed` — `install.sh` (`apply_pending_update()` extraction branches) |
| warning | `Error: Required extraction tool '$extractor' not found; install it and retry` | Missing extractor during an update. | Install it. | JetBrains/junie @ `cf897aed` — `install.sh` (`apply_pending_update()`: missing-extractor warning) |
| warning | `Error: Failed to create staging directory $staging` | Staging dir could not be created. | Check disk/permissions. | JetBrains/junie @ `cf897aed` — `install.sh` (`apply_pending_update()`: staging-directory failure) |
| warning | `Error: Failed to extract $zip_path; preserving update for retry` | Archive kept for a later retry. | Retry later. | JetBrains/junie @ `cf897aed` — `install.sh` (`apply_pending_update()`: extract-failure branches) |
| warning | `Error: Failed to move existing version aside` | The swap failed before install. | Retry. | JetBrains/junie @ `cf897aed` — `install.sh` (`apply_pending_update()`: move-aside failure) |
| warning | `Error: Failed to install new version into $VERSIONS_DIR/$version` | Install into the versions dir failed. | Retry. | JetBrains/junie @ `cf897aed` — `install.sh` (`apply_pending_update()`: install-into-versions failure) |
| warning | `Update file not found: $zip_path` | A staged archive vanished. | Retry. | JetBrains/junie @ `cf897aed` — `install.sh` (`apply_pending_update()`: `Update file not found`) |

## CLI messages documented verbatim by the docs

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| warning | `passing --channel without update prints a warning and has no effect` | `--channel` on the root command. | Use `junie update --channel=<name>`. | rust/configs/fixtures/junie/parameters.txt#managed-launcher-options |
| stderr notice | "printing a notice to `stderr` in headless runs when `.junie` files are skipped" (paraphrase of the documented trust notice) | Project untrusted → `.junie` isolated. | Pass `--trust-project` / `JUNIE_TRUST_PROJECT=true`. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Project trust) |
| startup header | "After the interactive UI opens an untrusted project, its startup header explains that project files remain available while project-provided Junie configuration is not loaded." (paraphrase) | Untrusted-project header. | Trust the project if you want its config. | same |
| one-off notice | "If a marker still cannot be written and verified, the trust selection applies to the current run only, and Junie says so once so that you know it will ask again next launch." (paraphrase) | Trust could not be persisted. | Fix keychain/secret-service. | same |
| error | "Restart requires the managed launcher. Direct binary or JAR runs stay open and show an error instead." | `/restart` on a non-managed run. | Use the managed launcher. | rust/configs/fixtures/junie/junie-cli.txt (Quit the session) |
| profile load | "If a referenced environment variable is not set, the profile fails to load and Junie reports an error identifying the missing variable." (paraphrase) | `${VAR}` unresolved in a model profile. | Set the variable. | rust/configs/fixtures/junie/custom-llm-models.txt#environment-variables |
| effort | "Fails with an error listing the model's supported efforts if the value is unsupported or blank." | Bad `--effort`. | Use a listed effort. | rust/configs/fixtures/junie/parameters.txt (`--effort`) |
| auth command | "trims standard output and fails the request without logging token text on non-zero exit codes, timeouts, empty output, or invalid HTTP header values." | Model-profile `auth` command failed. | Fix the command / raise `timeoutMs`. | rust/configs/fixtures/junie/custom-llm-models.txt#command-based-authentication |
| header precedence | "One warning naming the ignored source is logged without secret values." | Two sources set the same header. | Remove the duplicate. | same |
| sandbox (TUI/ACP) | `Sandbox on` / `Sandbox off` in the prompt footer (documented as shown) | Current sandbox state. | — | rust/configs/fixtures/junie/junie-cli.txt (Sandbox mode) |
| sandbox (ACP reply) | "`/sandbox on` replies with the same notice as the TUI: the policy file path, whether the network is filtered or unrestricted, and whether the policy was just created with defaults. It also says the change applies from the next prompt." (paraphrase) | ACP sandbox acknowledgement. | — | same |
| sandbox blocking | "A prompt sent while execution is blocked fails with a message that lists the TUI and ACP recovery commands." (paraphrase) | Sandbox verification failed and execution is blocked. | Follow the listed commands. | same |
| sandbox override | "When launched with `--sandbox`, the `/sandbox` command cannot change the mode in either the TUI or ACP and reports the override." | Launch-flag overrides the toggle. | Relaunch without `--sandbox`. | same |
| setup (Ubuntu) | "Linux packages offer Review Setup with the absolute path of their bundled `junie-sandbox-setup.sh`… run it with `--check`… If supported, run the displayed `sudo /bin/bash -p -- /absolute/path/junie-sandbox-setup.sh` command." | AppArmor user-namespace restriction. | Inspect and run the script with `--check`, then sudo. | same |
| sandbox monitoring | "Missing `strace`, restricted tracing, or an incomplete trace produces a monitoring warning; sandbox protection remains active." | Linux trace monitoring degraded. | Install strace, re-enable `/sandbox`. | same |
| violation note | "Violation monitoring: recorded denials appear above the prompt during a task and remain in the transcript afterward. Expand the note to see operations, paths or hosts, occurrence counts, and command previews." | Sandbox denial report. | Expand the note. | same |
| policy edit flow | "Junie CLI shows the exact path and before/after content and requires you to give a fresh Allow once approval for every change, including undo. Your request alone is not approval; brave mode and saved approvals cannot bypass this confirmation." | Editing `~/.junie/sandbox.json` through the agent. | Approve explicitly; the agent must use a native edit tool naming only that path. | same |
| git diagnostics | "Junie asks git where its directories are and automatically allows them after verifying that the external metadata belongs to the current worktree." | Worktree/submodule git-dir allowance. | If you disagree, list `${GIT_DIR}`/`${GIT_COMMON_DIR}` under `denyWrite`. | same |
| keymap | "Malformed JSON, unknown contexts … never crash Junie CLI: valid defaults remain active and concise startup warnings are surfaced." | Bad `keybindings.json`. | Read the warnings. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Syntax, conflicts and validation) |
| capture feedback | Terminal modifier-only presses show "neutral partial feedback (such as `ctrl + shift + `)"; otherwise the cell "stays at `Recording…`"; on macOS an Option+letter that composes a character "capture displays inline guidance to enable Use Option as Meta in your terminal settings". | Shortcut-capture states. | — | same#terminal-limitations-and-capture-feedback |
| status header | "a live 1-line status header shows the resolved keymap chain and detected keyboard protocol (for example, `Keymap: Auto (macOS + tmux) · Protocol: Kitty` or `Legacy (...)`)" | Keymap resolution summary. | — | same |

## Not established

- Junie's docs quote no runtime error text for a failed model request, an auth failure, a
  network failure, or a rejected prompt; the CLI is not open source, so no verbatim strings
  exist to read for those paths.
- No verbatim text is published for the `/mcp` list's per-server diagnostics beyond the
  status names, nor for MCP OAuth errors (only "port and bind error" is named).
- No live run of `junie` was performed from this host, and the installer was not executed;
  nothing above is an observation.