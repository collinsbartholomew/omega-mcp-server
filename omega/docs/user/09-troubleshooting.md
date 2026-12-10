# 9. Troubleshooting

## "Unauthorized" / 401 on every run

Most common cause: a stale provider entry in Crush's machine state.

```sh
jq '.providers' ~/.local/share/crush/crush.json   # look for api_key: "$SOMETHING"
```

`crush.json` merges **after** `crushrc`, so an entry whose `api_key` references a
removed variable blanks the key. Delete provider entries that Omega manages:

```sh
jq 'del(.providers.nvidia1, .providers.nvidia2, .providers.nvidia3, .providers.nvidia4)' \
  ~/.local/share/crush/crush.json > /tmp/c && mv /tmp/c ~/.local/share/crush/crush.json
```

Then verify with a real completion, not just `crush models`:

```sh
crush run -m tokenharbor5/mimo-v2.5:free "say ok"
```

## Free allowance exhausted (429 on `:free`)

```sh
curl -s https://tokenharbor.ai/api/cli/free-tier -H "Authorization: Bearer $TOKENHARBOR_AGENT_1" \
  | jq '{exhausted, used_pct, reset_at}'
```

The free allowance is per account and per 7-day window. Omega drops that key's
free models automatically and the bridge rotates to an account with allowance.
Add more accounts (`TOKENHARBOR_AGENT_N`) to raise the pool.

## "another cycle is already running"

The daemon lock is held (by `run`). Stop the daemon or use `config`/`status`
which do not need it. Writers and `once` take the same lock on purpose.

## Bridge answers 401

`bridge.auth_token` is empty or the client is not sending it. Set a token and use
`Authorization: Bearer`, `x-goog-api-key` or `?key=`. The bridge validates
constantly-time and never forwards your token upstream.

## Bridge starts but a model is missing

- The key's tier/allowance cannot serve it (free exhausted, plan absent).
- The per-key free model list excludes it.
- The model or account is in cooldown/limit.
- `bridge models` prints the resolved catalog; the 503 body names the accounts that are between limits and when they return.

## MCP tools do not appear

- The server was registered with a path to a binary that moved.
- `clients.antigravity.only_if_installed` skipped the writer because the client
  directory does not exist yet.
- Restart the client after `write-*`; MCP registration is read at startup.

## Settings edits ignored

`config validate` explains; a running daemon rejects invalid edits by design and
keeps the old configuration. Check the log for "settings reload rejected".

## Windows notes

- Paths: Codex `%USERPROFILE%\.codex`, Antigravity `%USERPROFILE%\.gemini`,
  Zed `%APPDATA%\Zed`.
- Replacing a running binary: Omega renames the running image to `.stale`, moves
  the new one in, and starts it (a service manager sees one restart).
- Use `setx` (or the settings file) for credentials; `~/.zshrc` does not exist.

## Daemon not running after an update

Updates re-exec on Unix (same PID) or start a child on Windows. If a service
manager owns the process, confirm with `systemctl --user status` (Linux) or
`sc query` (Windows), then restart once; the new binary keeps its `.previous`
snapshot for rollback.
