# Aider — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Aider is Apache-2.0 and its whole status surface is in the
source, so this table is (a) the process exit codes `aider` returns via
`main()` → `sys.exit(status)`, (b) the exit codes argparse/shtab produce for
argument and completion handling, and (c) Aider's own provider-error catalogue —
`aider/exceptions.py`, a table of litellm exception classes each carrying a
retry flag and, for some, a user-facing description. Aider also *serves* no HTTP
API, so there are no server statuses; every HTTP status in play is one Aider
receives from a provider through litellm, and litellm normalises it into the
exception classes below.

Source read at commit `5dc9490bb35f9729ef2c95d00a19ccd30c26339c` (2026-05-22
07:02:20 -0700), cloned fresh from github.com/Aider-AI/aider. Paths are relative to
that repo root.

## Process exit codes (`aider/main.py`)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | Normal end of a session. `main()` returns `None` for the common paths (interactive session ended, `--exit`, `--show-prompts`, SwitchCoder), and `sys.exit(None)` exits 0. | Info | Nothing. | `aider/main.py:1273-1274` (`status = main(); sys.exit(status)`); `return` (None) at `aider/main.py:762`, `1148`, `1155` |
| `0` | `--shell-completions <shell>`: prints the completion script and `sys.exit(0)` immediately. | Info | Nothing. | `aider/main.py:506-510` |
| `0` | `--just-check-update`: `return 0 if not update_available else 1`. | Info | A non-zero here means an update exists. | `aider/main.py:725` |
| `0` | `--install-main-branch` succeeded / `--upgrade` succeeded: `return 0 if success else 1`. | Info | — | `aider/main.py:731, 736` |
| `1` | `register_models` failed (a `.aider.model.settings.yml` could not be loaded): prints `Error loading aider model settings: {e}`. | Error | Fix the YAML file named in the error. | `aider/main.py:350-351` |
| `1` | `register_litellm_models` failed: `Error loading model metadata models: {e}`. | Error | Fix `.aider.model.metadata.json`. | `aider/main.py:408-409` |
| `1` | A config file contains a line starting with `yes:` (a YAML gotcha that argparse mis-parses). Prints `Configuration error detected.` / `The file {file} contains a line starting with 'yes:'` / `Please replace 'yes:' with 'yes-always:' in this file.` | Error | Rename the key in the config file. | `aider/main.py:43-57, 482-486` |
| `1` | `--set-env` value not in `NAME=value` form: `Invalid --set-env format: {setting}` + `Format should be: ENV_VAR_NAME=value`. | Error | Fix the argument. | `aider/main.py:594-598` |
| `1` | `--api-key` value not in `provider=key` form: `Invalid --api-key format: {setting}` + `Format should be: provider=key`. | Error | Fix the argument. | `aider/main.py:606-610` |
| `1` | `--openai-api-base` in use and one of the file arguments is a directory: `{fname} is a directory, not provided alone.` + `Provide either a single directory of a git repo, or a list of one or more files.` | Error | Pass either a repo dir or files. | `aider/main.py:692-698` |
| `1` | A directory was passed with `--no-git`: `{dir} is a directory, but --no-git selected.` | Error | Drop `--no-git` or pass files. | `aider/main.py:708-710` |
| `1` | `--alias` value not in `alias:model-name` form: `Invalid alias format: {alias_def}` + `Format should be: alias:model-name`. | Error | Fix the argument. | `aider/main.py:770-773` |
| `1` | An `openrouter/` model was requested without `OPENROUTER_API_KEY` and the OAuth offer was declined: `Unable to proceed without an OpenRouter API key for model '{model}'.` (and the earlier warning `The specified model '{model}' requires an OpenRouter API key, which was not found.`) | Error | Set the key or complete the OAuth flow. | `aider/main.py:786-818` |
| `1` | OpenRouter OAuth reported success but the key is still absent: `OpenRouter authentication seemed successful, but the key is still missing.` | Error | Retry the login. | `aider/main.py:796-806` |
| `1` | No model could be selected (no `--model`, no usable keys): `select_default_model` returns falsy and `main` returns 1 (the reason message and any OAuth offer happen inside that function). | Error | Pass `--model` and/or set a provider key. | `aider/main.py:773-778` |
| `1` | `--lint-cmd` unparseable: `Unable to parse --lint-cmd "{lint_cmd}"` / `The arg should be "language: cmd --args ..."` / `For example: --lint-cmd "python: flake8 --select=E9"`. | Error | Fix the argument. | `aider/main.py:296-298, 1008-1012` (`lint_cmds is None` → `return 1`) |
| `1` | Coder construction raised `UnknownEditFormat`: prints `str(err)` and offers the edit-formats URL. | Error | Use a known edit format. | `aider/main.py:1053-1059` |
| `1` | Coder construction raised `ValueError`: prints `str(err)`. | Error | Fix the configuration it names. | `aider/main.py:1060-1063` |
| `1` | `--message-file` not found: `Message file not found: {path}`. | Error | Fix the path. | `aider/main.py:1136-1139` |
| `1` | `--message-file` unreadable: `Error reading message file: {e}`. | Error | Fix permissions/path. | `aider/main.py:1140-1144` |
| `1` | Repository sanity check failed: `Unable to read git repository, it may be corrupt?`, `The git repo does not seem to have a working tree?`, or `Aider only works with git repos with version number 1 or 2.` + `You may be able to convert your repo: git update-index --index-version=2` / `Or run aider --no-git to proceed without using git.` | Error | Repair the repo or pass `--no-git`. | `aider/main.py:415-448, 1044-1049` |
| `1` | `--test` given without `--test-cmd`: `No --test-cmd provided.` | Error | Pass `--test-cmd`. | `aider/main.py:1096-1099` |
| `1` | First-run synchronous import load failed: `Error loading required imports. Did you install aider properly?` after `{err}`, then `sys.exit(1)`. | Error | Repair the install. | `aider/main.py:1232-1239` |
| `2` (argparse default) | Unparseable command line (unknown flag, bad value, `--help`). argparse prints usage and exits; `--help`/`-h` uses the same exit path with code 0. | Info for `--help`; Error otherwise | Read the usage message; the full option list is generated by `aider/args.py` into `aider/website/docs/config/options.md`. | `aider/args.py:33-45` (configargparse parser) — exit code 2 is Python argparse's documented behaviour (`docs.python.org/3/library/argparse.html#argparse.ArgumentParser.error`), not an Aider constant |
| uncaught exception | `report_uncaught_exceptions()` is installed at the top of `main()`; an exception escaping `main()` prints a traceback and exits 1. | Error | Read the traceback. | `aider/main.py:452`, `aider/analytics.py` / `aider/utils.py` (`report_uncaught_exceptions`) |

## Aider's provider-error catalogue (`aider/exceptions.py`)

This is Aider's own status vocabulary: every litellm exception class Aider
recognises, with its retry decision and the description Aider shows the user.
`retry: True` = Aider sleeps and resends; `retry: False` = Aider stops and shows
the text. Aider asserts at import time that litellm contains no `*Error` class
missing from this list (`raise ValueError(f"{var} is in litellm but not in aider's exceptions list")`).

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `APIConnectionError` | Transport-level failure to the provider. | Warning (retry) | Retry; Aider doubles the delay. | `aider/exceptions.py:11` (`ExInfo("APIConnectionError", True, None)`) |
| `APIConnectionError` + boto3 in the message | Bedrock is configured but boto3 is missing. | Error (no retry) | `You need to: pip install boto3`. | `aider/exceptions.py:88-92` |
| `APIConnectionError` + "OpenrouterException" and "'choices'" | OpenRouter or its upstream is down/overloaded/rate-limiting. | Warning (retry) | Retry; description says "OpenRouter or the upstream API provider is down, overloaded or rate limiting your requests." | `aider/exceptions.py:93-100` |
| `APIError` + `"insufficient credits"` and `'"code":402'` in the text | Out of credits at the provider. | Error (no retry) | `Insufficient credits with the API provider. Please add credits.` | `aider/exceptions.py:102-111` |
| `APIError` (other) | Generic provider API error. | Warning (retry) | Retry. | `aider/exceptions.py:12` |
| `APIResponseValidationError` | The provider's response failed validation. | Warning (retry) | Retry. | `aider/exceptions.py:13` |
| `AuthenticationError` | The provider could not authenticate the key. | Error (no retry) | `The API provider is not able to authenticate you. Check your API key.` | `aider/exceptions.py:15-19` |
| `AzureOpenAIError` | Azure-specific error. | Warning (retry) | Retry. | `aider/exceptions.py:20` |
| `BadGatewayError` | Provider's servers down/overloaded. | Warning (retry) | `The API provider's servers are down or overloaded.` | `aider/exceptions.py:22-24` |
| `BadRequestError` | Malformed request. | Error (no retry) | Fix the request/model. | `aider/exceptions.py:25` |
| `BudgetExceededError` | A budget cap was hit. | Warning (retry, by Aider's table) | Note: Aider still retries this one. | `aider/exceptions.py:26` |
| `ContentPolicyViolationError` | Provider refused on safety grounds. | Warning (retry, by Aider's table) | `The API provider has refused the request due to a safety policy about the content.` | `aider/exceptions.py:27-32` |
| `ContextWindowExceededError` | The prompt does not fit. **Special-cased**: Aider sets `exhausted = True`, breaks out of the retry loop without retrying, and shows the token-limit report. | Error (handled separately) | Drop files (`/drop`), `/clear`, or split files. | `aider/exceptions.py:33`; `aider/coders/base_coder.py:1464-1466`, `1628-1665` |
| `ImageFetchError` | The provider could not fetch an attached image. | Error (no retry) | `The API provider was unable to fetch one or more images.` | `aider/exceptions.py:34-36` |
| `InternalServerError` | Provider 5xx. | Warning (retry) | `The API provider's servers are down or overloaded.` | `aider/exceptions.py:37-39` |
| `InvalidRequestError` | The request was rejected as invalid. | Warning (retry, by Aider's table) | Retry; if it persists, change the request. | `aider/exceptions.py:40` |
| `JSONSchemaValidationError` | Tool/function schema invalid. | Warning (retry) | Check function definitions. | `aider/exceptions.py:41` |
| `NotFoundError` | The endpoint/model was not found. | Error (no retry) | Check `--openai-api-base`/model name. | `aider/exceptions.py:42` |
| `PermissionDeniedError` | Key lacks permission. | Error (no retry) | `Permission was denied. Check your API key and/or credentials.` | `aider/exceptions.py:43-46` |
| `OpenAIError` | OpenAI generic error. | Warning (retry) | Retry. | `aider/exceptions.py:47` |
| `RateLimitError` | Rate limited (HTTP 429 from any provider). | Warning (retry) | `The API provider has rate limited you. Try again later or check your quotas.` | `aider/exceptions.py:48-52` |
| `RouterRateLimitError` | Router/gateway rate limit (e.g. OpenRouter). | Warning (retry) | Retry. | `aider/exceptions.py:53` |
| `ServiceUnavailableError` | Provider 503. | Warning (retry) | `The API provider's servers are down or overloaded.` | `aider/exceptions.py:54-56` |
| `UnprocessableEntityError` | Provider 422. | Warning (retry) | Retry. | `aider/exceptions.py:57` |
| `UnsupportedParamsError` | The endpoint rejected a parameter Aider sent. | Warning (retry) | Remove the offending param via model settings. | `aider/exceptions.py:58` |
| `Timeout` | The provider timed out. | Warning (retry) | `The API provider timed out without returning a response. They may be down or overloaded.` | `aider/exceptions.py:59-62` |
| unknown litellm exception | `get_ex_info` falls through to `ExInfo(None, None, None)` — `retry` is `None`, so `should_retry` is falsy and Aider stops. | Error | Surface the exception text as-is. | `aider/exceptions.py:119` (`return self.exceptions.get(ex.__class__, ExInfo(None, None, None))`) |
| `FinishReasonLength` (Aider's own) | The provider stopped because the output limit was hit. For models without `supports_assistant_prefill` Aider treats it as exhausted context; otherwise it continues the message itself. | Warning | Use a model with prefill support, or raise the output limit. | `aider/coders/base_coder.py:1483-1500` |
| `KeyboardInterrupt` | The user pressed Ctrl-C during a turn. Aider appends `^C KeyboardInterrupt` to the chat and replies `I see that you interrupted my previous reply.` | Info | Nothing. | `aider/coders/base_coder.py:1501-1503, 1597-1606` |
| `UnknownEditFormat` | The requested edit format is not registered. | Error | The CLI path prints it and exits 1. | `aider/main.py:1053-1059` |

## Not established

- Aider itself issues no HTTP requests that a caller must interpret, so there is no
  server-side status table; every HTTP status in play is produced by the provider and
  normalised by litellm into the classes above. Aider does not publish which litellm
  version maps which status to which class.
- The exact argparse exit code (2) is Python's documented behaviour, not an Aider
  constant.
- No live run of `aider` was performed from this host, so no exit code was observed
  directly; all rows are read from the source.

Cite the source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.