# Aider — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the literal strings Aider prints through its IO layer
(`io.tool_output`, `io.tool_warning`, `io.tool_error`) and through `print()`, read
from the source at commit `5dc9490bb35f9729ef2c95d00a19ccd30c26339c`
(2026-05-22 07:02:20 -0700), github.com/Aider-AI/aider. `{}` placeholders are
filled by Aider at runtime. The startup banner (`Coder.get_announcements`) is
included because it is the first thing a caller sees and it reports the exact
model/edit-format/repo-map state that governs routing.

## Startup banner (`aider/coders/base_coder.py:207-292`, printed by `show_announcements`)

These are Info-level, printed in order, first line bold.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| info | `Aider v{__version__}` | Version line, always first. | Record it; behaviour changes across versions. | `aider/coders/base_coder.py:209` |
| info | `Model: {main_model.name} with {edit_format} edit format` (or `Main model: ...` when a distinct weak model exists) | The model and edit format actually in use. `, {thinking_tokens} think tokens`, `, reasoning {effort}`, `, prompt cache`, `, infinite output` are appended when those apply. | This is the authoritative model string; a routing layer must match it. | `aider/coders/base_coder.py:212-237` |
| info | `Editor model: {name} with {edit_format} edit format` | Only for the `architect` edit format. | — | `aider/coders/base_coder.py:239-244` |
| info | `Weak model: {weak_model.name}` | A separate weak model is configured. | — | `aider/coders/base_coder.py:246-248` |
| info | `Git repo: {rel_repo_dir} with {num_files:,} files` | The detected repo and its tracked-file count. | — | `aider/coders/base_coder.py:252-253` |
| warning | `Warning: For large repos, consider using --subtree-only and .aiderignore` + `See: {urls.large_repos}` | Shown when the repo has more than 1000 tracked files. | Consider `--subtree-only`. | `aider/coders/base_coder.py:254-259` |
| info | `Git repo: none` | No git repo in play. | — | `aider/coders/base_coder.py:260` |
| info | `Repo-map: using {map_tokens} tokens, {refresh} refresh` | The repo map is on and its size. | — | `aider/coders/base_coder.py:264-269` |
| warning | `Warning: map-tokens > {max_map_tokens} is not recommended. Too much irrelevant code can confuse LLMs.` | Map budget exceeds twice the model's repo-map allowance. | Lower `--map-tokens`. | `aider/coders/base_coder.py:269-275` |
| info | `Repo-map: disabled because map_tokens == 0` / `Repo-map: disabled` | Map turned off. | — | `aider/coders/base_coder.py:276-280` |
| info | `Added {fname} to the chat.` / `Added {rel_fname} to the chat (read-only).` | Files in the chat context. | — | `aider/coders/base_coder.py:282-288` |
| info | `Restored previous conversation history.` | A previous chat history was restored (`.aider.chat.history.md`). | — | `aider/coders/base_coder.py:290-291` |
| info | `Multiline mode: Enabled. Enter inserts newline, Alt-Enter submits text` | Multiline input is on. | — | `aider/coders/base_coder.py:293-294` |

## Startup warnings and errors (`aider/main.py`, `aider/models.py`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| warning | `Warning: {model} expects these environment variables` followed by `- {key}: {status}` per key, and on Windows `Note: You may need to restart your terminal or command prompt for \`setx\` to take effect.` | The model has known key requirements and at least one is unset (`Not set`). | Set the listed keys. | `aider/models.py:1167-1179` |
| warning | `Warning for {model}: Unknown which environment variables are required.` | Aider has no key metadata for this model. | Check the provider's own docs. | `aider/models.py:1181-1183` |
| warning | `Warning for {model}: Unknown context window size and costs, using sane defaults.` + `Did you mean one of these?` + `- {match}` per fuzzy match | Unknown model name. | Pick a suggested name or supply `--model-metadata-file`. | `aider/models.py:1188-1200` |
| error | `Model '{url_part}' is not available` (printed in red: `\033[91m...\033[0m`) | OpenRouter could not serve the requested model. | Change the model. | `aider/models.py:298` |
| error | `Error fetching openrouter info: {e}` | The OpenRouter model listing could not be fetched. | Check the network/key. | `aider/models.py:322` |
| error | `Unable to count tokens: {err}` | Token counting failed (the model's tokenizer is unavailable). | Cost/token reporting is degraded, the request still proceeds. | `aider/models.py:655, 669` |
| error | `Error loading aider model settings: {e}` (exit 1) | `.aider.model.settings.yml` failed to load. | Fix the file. | `aider/main.py:350` |
| error | `Error loading model metadata models: {e}` (exit 1) | `.aider.model.metadata.json` failed to load. | Fix the file. | `aider/main.py:408` |
| error | `Error when trying to read {gitignore_file}: {e}` / `Error when trying to write to {gitignore_file}: {e}` | `.gitignore` handling failed. | Fix the file; `You can skip this check with --no-gitignore` / `Added {patterns} to .gitignore` are the surrounding messages. | `aider/main.py:182-206` |
| warning | `{message}` for git user.name / user.email being unset — `Update git name with: git config user.name "Your Name"`, `Update git email with: git config user.email "you@example.com"` | Commit attribution will be wrong. | Configure git identity. | `aider/main.py:147-151` |
| warning | `Terminal does not support pretty output (UnicodeDecodeError)` | Rich/pretty output fell back to plain. | Set a UTF-8 locale. | `aider/main.py:587` |
| error | `Unable to create git repo in {git_root}` / `Git repository created in {git_root}` | Repo auto-creation result. | — | `aider/main.py:93-97` |
| error | `Unable to read git repository, it may be corrupt?` (+ `error_msg`) | Repo unreadable. | Repair or `--no-git`. | `aider/main.py:446-447` |
| error | `The git repo does not seem to have a working tree?` | Bare repo. | Use a worktree. | `aider/main.py:417` |
| error | `Aider only works with git repos with version number 1 or 2.` | Unsupported index version. | `You may be able to convert your repo: git update-index --index-version=2` / `Or run aider --no-git to proceed without using git.` | `aider/main.py:440-442` |
| error | `Configuration error detected.` / `The file {config_file} contains a line starting with 'yes:'` / `Please replace 'yes:' with 'yes-always:' in this file.` | A YAML bool key broke argparse. | Rename the key. | `aider/main.py:51-54` |
| info | `Config files search order, if no --config:` + `  - {file} {exists}` per file (verbose only) | Which `.aider.conf.yml` files were considered, in order. | Use with `--verbose`. | `aider/main.py:489-492` |
| info | `Loaded model settings from:` + `  - {file_loaded}` / `No model settings files loaded` / `Searched for model settings files:` + `  - {file}` (verbose) | Model-settings discovery result. | — | `aider/main.py:344-356` |
| info | `Imports loaded and installs file updated` / `Not first run, loading imports in background thread` / `First run for this version and executable, loading imports synchronously` | First-run import behaviour. | — | `aider/main.py:1223, 1246-1249` |
| warning | `Error in loading imports: {e}` | A slow import failed on first run. | Usually harmless (background thread). | `aider/main.py:1252-1257` |
| error | `Error loading required imports. Did you install aider properly?` (exit 1, first run) | The synchronous first-run import failed. | Reinstall. | `aider/main.py:1236-1239` |
| warning | `--openai-api-type is deprecated, use --set-env OPENAI_API_TYPE=<value>` | Deprecated switch. | Migrate. | `aider/main.py:628` |
| info | `Analytics have been permanently disabled.` / `For more info: {urls.analytics}` | Analytics opt-out confirmation. | — | `aider/main.py:644-656` |
| info | `OpenRouter successfully connected.` | The device OAuth flow yielded a key. | — | `aider/main.py:797-798` |
| error | `OpenRouter authentication seemed successful, but the key is still missing.` (exit 1) | OAuth flow done, key absent. | Retry login. | `aider/main.py:802-806` |
| error | `Unable to proceed without an OpenRouter API key for model '{model}'.` (exit 1) | No key and OAuth declined. | Set the key. | `aider/main.py:809-818` |
| warning | `The specified model '{model}' requires an OpenRouter API key, which was not found.` | Pre-OAuth warning. | — | `aider/main.py:787-790` |
| error | `The OpenAI API key is not set` / other provider-key messages from litellm | Surfaced verbatim through the exception handler below. | Set the key. | `aider/coders/base_coder.py:1477-1486` (relays `str(err)`) |
| info | `Dry run enabled, skipping commit.` | `--commit --dry-run`. | — | `aider/main.py:1091` |

## Runtime / turn-level messages (`aider/coders/base_coder.py`, `aider/models.py`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| warning + error | `{str(err)}` then the exception's description, or just `{str(err)}` when there is no description | A provider rejection. The description comes from `aider/exceptions.py` (e.g. `The API provider is rate limited you. Try again later or check your quotas.`). | If retryable, Aider will say so next; otherwise fix the cause. | `aider/coders/base_coder.py:1477-1486` |
| info | `Retrying in {retry_delay:.1f} seconds...` | Aider is backing off before resending. | Wait; do not resend yourself. | `aider/coders/base_coder.py:1487`, `aider/models.py:1078` |
| error | `Your estimated chat context of {input_tokens:,} tokens exceeds the {max_input_tokens:,} token limit for {model_name}!` followed by `To reduce the chat context:` / `- Use /drop to remove unneeded files from the chat` / `- Use /clear to clear the chat history` / `- Break your code into smaller files` / `It's probably safe to try and send the request, most providers won't charge if the context limit is exceeded.`, then a confirm prompt `Try to proceed anyway?` | Pre-flight token check failed. | Answer the prompt; declining aborts the send (`return`). | `aider/coders/base_coder.py:1397-1415` |
| error | `Model {model_name} has hit a token limit!` / `Token counts below are approximate.` / `Input tokens: ~{input_tokens:,} of {max_input_tokens:,}{inp_err}` / `Output tokens: ~{output_tokens:,} of {max_output_tokens:,}{out_err}` / `Total tokens: ~{total_tokens:,} of {max_input_tokens:,}{tot_err}` where the suffixes are ` -- possibly exceeded output limit!`, ` -- possibly exhausted context window!` (fudge factor 0.7) | The exhausted-context report after a `ContextWindowExceededError` or a `FinishReasonLength` without prefill support. | Reduce context or raise limits. | `aider/coders/base_coder.py:1628-1665` |
| info | `FinishReasonLength exception: you sent too many tokens` | Inserted as an assistant message when the output limit was hit without prefill. | Raise the output limit or use a prefill-capable model. | `aider/coders/base_coder.py:1533-1541` |
| warning | `{traceback lines}` then `{str(err)}` | Any other exception during the turn. | Read the traceback. | `aider/coders/base_coder.py:1503-1508` |
| info | `I see that you interrupted my previous reply.` | After a Ctrl-C, inserted as the assistant reply (the user message gets `\n^C KeyboardInterrupt`). | — | `aider/coders/base_coder.py:1597-1606` |
| info | `Usage report` block (token/cost summary printed by `show_usage_report`) | Per-turn accounting. | — | `aider/coders/base_coder.py:1519` |
| error | `Model '{name}' is not available` / `Error fetching openrouter info: ...` | OpenRouter model availability. | — | `aider/models.py:298, 322` |
| info | `Models which match "{search}":` + `- {model}` / `No models match "{search}".` | `--list-models` output. | — | `aider/models.py:1275-1279` |
| error | `Usage: python models.py <model_name> or python models.py --yaml` | `aider/models.py` used as a script. | — | `aider/models.py:1319` |
| error | `Error: Model '{url_part}' is not available` | OpenRouter model lookup failed. | — | `aider/models.py:298` |
| info | `Loading litellm...` | Printed during lazy import. | — | `aider/llm.py:35` |
| info | `You can skip this check with --no-show-model-warnings` | Model sanity check found a problem and is about to offer a URL. | Rerun with `--no-show-model-warnings`. | `aider/main.py:1019-1023` |
| info | `Open documentation url for more info?` / `Open documentation about edit formats?` / `Open documentation URL for more info?` | `io.offer_url` prompts that accompany several errors. | Decline to continue. | `aider/main.py:1017, 1058, 817` |

## Not established

- Aider has no fixed message catalogue; strings are assembled inline, so the list above is
  every literal string on an error/warning path in `aider/main.py`,
  `aider/coders/base_coder.py` (turn path), `aider/models.py` and `aider/llm.py`, not a
  complete dump of all `print` calls in the package.
- `aider/commands.py` (slash commands) and `aider/io.py`'s Rich formatting were skimmed, not
  catalogued; their per-command output strings are not listed here.
- No live run was performed, so nothing here is an observed capture rather than a source
  reading.