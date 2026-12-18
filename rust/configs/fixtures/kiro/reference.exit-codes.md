<!-- Vendored 2026-12-17 from https://kiro.dev/docs/reference/exit-codes as the page's published Markdown twin (.md). sha256 of that Markdown: cadf930223cfeca091d512f980ec9b763729c282bc567fc85f3637a99a45e975 -->

> ## Documentation Index
> Fetch the complete documentation index at: https://kiro.dev/llms.txt
> Use this file to discover all available pages before exploring further.

# Exit codes

> CLI exit codes for scripting and CI/CD integration

Kiro CLI returns specific exit codes to indicate operation status. Use these in scripts and CI/CD pipelines to detect success, failures, and specific error conditions.

## Exit code reference

| Code | Name | Description |
|------|------|-------------|
| 0 | Success | Command completed successfully |
| 1 | Failure | General failure (auth error, invalid args, operation failed) |
| 3 | MCP Startup Failure | A server required by `--require-mcp-startup` did not start |
| 4 | Requested Agent Not Found | The agent a non-interactive run named, or in Kiro CLI 3.5.0 or later the `--mode` it requested, was unavailable on the selected agent engine |

## Requiring MCP servers

By default, MCP server failures are logged as warnings but don't affect the exit code. Use `--require-mcp-startup` to wait for configured MCP servers before a run begins:

```bash
kiro-cli chat --require-mcp-startup --no-interactive "Run task"
```

If a required server does not start, Kiro CLI exits with code 3. In a non-interactive V3 run, this includes a server failure, an undetermined startup state, or no reported status within 30 seconds.

**ℹ️ Info:** Use `--require-mcp-startup` in CI/CD pipelines where MCP tools are essential. This prevents the task from starting without the expected tools.

<a id="requested-agent-not-found" />

## Requested agent or mode unavailable

A non-interactive run (`--no-interactive`, V2 or V3) exits with code 4 when its named agent isn't available on the selected agent engine. In Kiro CLI 3.5.0 or later, a V3 run with no named agent also exits with code 4 when its requested mode is unavailable:

- A run names an agent with `--agent` on either engine. If that agent isn't found, the run exits 4.
- On V3, a fresh session also names the `chat.defaultAgent` setting. If that configured default is unavailable, the run exits 4. In Kiro CLI 3.6.2 or later, a `chat.defaultAgent` that no agent file provides prints a warning and the run continues on the default agent, unless the run also passes `--mode`, which keeps exit 4. A configured default whose agent file the engine refuses still exits 4.
- In Kiro CLI 3.6.2 or later, on V3, `--agent kiro_default` and `--agent kiro_planner` run the V3 default and plan agents. Unless an agent file defines `kiro_guide`, `--agent kiro_guide` exits 4 because V3 has no guide agent, and the message names `--agent-engine v2`.
- A run with no named agent is not gated by its agent. This includes resumed sessions without `--agent`.
- In Kiro CLI 3.5.0 or later, a V3 run with no named agent that passes `--mode` exits 4 when the session does not offer that mode. A local session prints `mode "<mode>" is not offered by this session, stopping (exit 4)`. A cloud session (`--cloud`) prints `mode "<mode>" is not available in this cloud session, stopping (exit 4)` and adds the reason when it has one; spec mode runs only in local sessions, so `--mode spec` in a cloud run prints `mode "spec" is not available in this cloud session, stopping (exit 4) — spec modes run only in local sessions`.
- A run that names an agent ignores `--mode` with a warning on stderr and is not gated by it. See [Session mode](https://kiro.dev/docs/cli/headless.md#session-mode).

On V3, a named agent that exists only in the V2 format also counts as unavailable. In Kiro CLI 2.37 or later, a stopped run says `stopping (exit 4)` and, for a V2-format agent, names the `kiro-cli agent upgrade <directory>` command for that agent's directory. Run it, then retry. See [Upgrading agent configs](https://kiro.dev/docs/cli/v3/upgrade-agent.md#upgrade-one-directory-from-the-shell).

Exit code 4 applies regardless of `--trust-all-tools`.

**⚠️ Warning:** Kiro can detect the missing agent after the turn has started. In that case, the built-in default agent may already have done some work, including tool calls, before the run stops with exit code 4. Any output already written to stdout stays there.

Other `--agent` failures do not exit 4. They report the error and exit with code 1.

## Scripting examples

Handle different exit codes to take appropriate action in your automation:

### Bash script

```bash
#!/bin/bash
kiro-cli chat --require-mcp-startup --no-interactive --trust-all-tools "Run analysis"
exit_code=$?

case $exit_code in
    0) echo "Success" ;;
    3) echo "MCP servers failed to start"; exit 1 ;;
    4) echo "Requested agent or mode not available"; exit 1 ;;
    *) echo "Failed with code $exit_code"; exit $exit_code ;;
esac
```

### CI/CD pipeline

```yaml
- name: Run Kiro task
  run: |
    kiro-cli chat --require-mcp-startup --no-interactive --trust-all-tools "Analyze code"
  continue-on-error: false
```

## Hook exit codes

[Hooks](https://kiro.dev/docs/hooks.md) use a separate set of exit codes to control tool execution:

| Code | Behavior |
|------|----------|
| 0 | Hook succeeded |
| 2 | (PreToolUse only) Block tool execution; STDERR returned to LLM |
| Other | Hook failed; STDERR shown as warning |

## Best practices

- **Use `--require-mcp-startup` in CI/CD** when your tasks depend on MCP tools
- **Add verbose logging** (`-v` or `-vv`) when debugging exit code issues
- **Check exit codes explicitly** rather than relying on implicit shell behavior
- **Separate MCP failures from general failures** to provide better error messages to users
