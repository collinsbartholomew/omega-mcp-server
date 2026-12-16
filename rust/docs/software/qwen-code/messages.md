# Qwen Code — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** literal, verbatim strings the Qwen Code CLI writes to stderr/stdout
— the safety warnings, the persistent-retry heartbeat, and the tool-denial lines it
sanitises. These are the strings a caller can pattern-match on.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Startup warning (stderr) | `Warning: running headless with --yolo / approval-mode=yolo and no sandbox. All tool calls (shell, write, edit) auto-execute at this process's privilege level. Configure tools.executionSandbox on Linux or a supported legacy sandbox via --sandbox / QWEN_SANDBOX, or set QWEN_CODE_SUPPRESS_YOLO_WARNING=1 to silence this notice.` | `HEADLESS_YOLO_NO_SANDBOX_WARNING` — non-interactive run in YOLO approval mode with no sandbox configured. Not emitted when a sandbox is configured, when already inside a sandbox (any non-empty `SANDBOX` env counts), or when approval mode is not `yolo` | Add a sandbox or set `tools.sandbox`; suppress deliberately only after review | `packages/serve/src/support/utils/headlessSafetyWarnings.ts:10-14, 22-56` (re-exported from `packages/cli/src/utils/headlessSafetyWarnings.ts`); documented at `docs/users/configuration/settings.md` and `docs/users/features/headless.md` |
| Persistent retry heartbeat (stderr) | `[qwen-code] Waiting for API capacity... attempt 3, retry in 45s` (attempt number and delay vary; second example is `... retry in 15s`) | Persistent retry mode (`QWEN_CODE_UNATTENDED_RETRY=1`) waiting out a 429/529. Printed every 30 s to keep CI runners alive | Do not kill the process on stderr silence; the run is alive | `docs/users/features/headless.md` "Monitoring" |
| Persistent retry note | Heartbeat lines "do not appear in stdout, so JSON output piped to other tools remains clean" | Diagnostic channel separation | Parse stdout only | `docs/users/features/headless.md` "Monitoring" |
| Denied tool needing approval (stderr) | `Warning: Tool "<toolName>" requires user approval but cannot execute in non-interactive mode.\nTo enable automatic tool execution, use the -y flag (YOLO mode):\nExample: qwen -p 'your prompt' -y\n\n` | A tool call was denied because approval was required and the run is non-interactive text mode. `<toolName>` is sanitised (whitespace collapsed, ANSI/control/Unicode-format chars stripped, length bounded by `TOOL_NAME_ECHO_LIMIT`) | Pass `-y` / `--approval-mode=yolo`, or change the approval mode | `packages/cli/src/utils/errors.ts:205-214, 246-252` |
| Denied tool for another reason (stderr) | `Warning: Tool "<toolName>" was not run: <reason>` or `... was not run: the call was denied.` | Denied by a hook, a deny rule, or plan mode — *not* fixable by changing approval mode. `<reason>` is sanitised and capped at 500 chars (`DENIAL_REASON_ECHO_LIMIT`) | Fix the hook/deny rule; re-sending unchanged will be denied again | `packages/cli/src/utils/errors.ts:200, 216-219, 256-258` |
| Cancellation | `Operation cancelled.` | `FatalCancellationError('Operation cancelled.')`; in JSON mode a `JsonFormatter.formatError(cancellationError, exitCode)` object is written to stderr, otherwise the plain message | Stop; not a provider failure | `packages/cli/src/utils/errors.ts:272-289` |
| Redirect warning | `QWEN_HOME points to "<active>" but no settings.json was found there. Existing config remains at "<legacy>" — OAuth tokens, settings, memory, extensions, and skills are not auto-migrated. Copy them manually if you want them to apply at the new location.` | `QWEN_HOME` redirected but no `settings.json` at the new location while one exists at the legacy path. One-shot warning; nothing is auto-copied | Copy the state manually, or unset `QWEN_HOME` | `packages/cli/src/config/settings.ts:1203-1234` |
| Malformed workspace settings (debug log) | `Workspace settings <filePath> have invalid JSON (<parse error>).` | Workspace-scope `settings.json` failed `JSON.parse`; a copy is preserved to `<filePath>.corrupted` and the file is reset to `{}` | Repair the file from the `.corrupted` copy | `packages/cli/src/config/settings.ts:1401-1403, 1394, 1472-1489` |
| Malformed workspace settings (cannot preserve) | `Cannot preserve malformed workspace settings <filePath>: <reason>` | Preservation of the corrupt copy failed (linked/symlinked settings, file changed before preservation, or the copy path resolves to the original) | Repair the original file manually; Qwen will not auto-recover linked settings | `packages/cli/src/config/settings.ts:1459-1470, 1415-1418, 1437-1441` |
| Malformed workspace settings (cannot reset) | `Could not reset malformed workspace settings <filePath>: <reason>. Using empty Workspace settings; the preserved copy is <corruptedPath>.` | The reset write to `{}` failed; the run continues with empty workspace settings | Note that workspace settings are absent this run | `packages/cli/src/config/settings.ts:1493-1498` |
| Corruption copy path | `<filePath>.corrupted` (`CORRUPTED_SUFFIX = '.corrupted'`) | File-suffix convention for the preserved copy of a malformed workspace `settings.json` | Restore from this suffix | `packages/cli/src/config/settings.ts:1236, 1394` |

## Not established

- Verbatim strings for authentication (`Please set an Auth method in your ~/.qwen/settings.json or specify one of the following environment variables before running: ...`) were not
  transcribed: the `validateNonInteractiveAuth` equivalent exists in the fork but the exact
  string was not read.
- The `qwen serve` daemon's wire messages/JSON-RPC error texts were not read
  (`packages/serve/src/support/` only yielded the headless-warning constant).
- Quota/overage dialog copy (EmptyWalletDialog, OverageMenuDialog lineage) was not read.
- `--verbose` / debug-log output strings were not enumerated.