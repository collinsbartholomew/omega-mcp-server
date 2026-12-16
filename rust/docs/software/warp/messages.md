# Warp — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

All strings are verbatim from docs.warp.dev (read 2026-12-13). Statusline labels
and prompts are quoted exactly as the docs write them.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Login failed | `Login failed` (the CLI "names the underlying cause" alongside it) | Browser sign-in rejected or timed out | `Ctrl+C`, re-run `warp`; check network/proxy/firewall | https://docs.warp.dev/agents/cli/reference/ |
| Not logged in (oz CLI) | `You are not logged in.` | An `oz` command needing auth ran while signed out | Run `oz login` | Warp Automation Platform CLI docs (`docs.warp.dev/_llms-txt/agents.txt`) |
| Resume failed | `Could not restore conversation` | `warp --resume` could not load the token's conversation | Re-check the token; use `/conversations` for local ones | https://docs.warp.dev/agents/cli/reference/ |
| Exit hint | `ctrl-c again to exit` (statusline, shown ~1 second) | A `Ctrl+C` at an idle prompt; the next one exits | Press again to exit | https://docs.warp.dev/agents/cli/reference/ |
| Resume hint at exit | `To continue this conversation, run: \`warp --resume ...\`` | Printed when a session exits | Save the token to resume | same |
| Shell mode | `Shell mode` (statusline label) | `!` at the input start puts the CLI in shell mode | Prompt marker changes `>` → `!` | same |
| Voice listening | `Listening` (footer while recording) | Voice input active | Press `Enter` to stop; `Esc` cancels transcription | https://docs.warp.dev/agents/cli/ (voice input) |
| Busy terminal notice | A notice in the statusline when a shell command is submitted while the terminal is busy ("One command runs in the session at a time") | Input is kept, command not run | Wait for the running command | https://docs.warp.dev/agents/cli/ |
| Config invalid value | The CLI "logs the problem and uses the default for that setting instead" (no fixed text) | One bad value in `settings.toml` | Fix the key | https://docs.warp.dev/agents/cli/configuration/ |
| Config unparsable | The CLI "starts with default settings" (no fixed text) | The whole settings.toml failed to parse | Fix or remove the file | same |
| Indexing states | `Synced` · `Discovering files` · `Failed` · `Codebase too large` | Codebase Context status indicators (Settings > Code > Indexing and projects) | See status-codes.md | https://docs.warp.dev/agents/capabilities/codebase-context/ |
| Auto-approve toggle | `▶▶` statusline indicator, "highlighted when it's on" | Auto-approve state | Click to toggle | https://docs.warp.dev/agents/cli/configuration/ |
| Vim mode | `NOR` / `INS` (statusline, "shown only when Vim mode is enabled") | Active Vim mode | `/vim-mode` toggles | same |
| Git statusline formats | `master • ↑1` (branch + ahead/behind) and the Git diff chip showing changed files with line additions/deletions | Repo status inline | — | same |
| Command allowlist examples (docs) | `which .*`, `ls(\s.*)?`, `grep(\s.*)?`, `find .*`, `echo(\s.*)?` | Documented read-only allowlist regexes users commonly add | Commands in the allowlist always auto-execute, even if not read-only | https://docs.warp.dev/agents/capabilities/agent-profiles-permissions/ |
| Command denylist examples (docs) | `wget(\s.*)?`, `curl(\s.*)?`, `rm(\s.*)?`, `eval(\s.*)?` | Documented default denylist regexes | Denylist wins over allowlist and "Always allow" | same |

## Not established

- **Most Warp UI copy** (agent-run banners, diff-review prompts, cloud-run
  statuses in the Agent Management Panel) is rendered from the app's webview and
  is not published as text; only the strings quoted above are documented.
- **Warp's inference-gateway error text** is not published.