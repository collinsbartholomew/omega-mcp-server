# Aider — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** Aider is Apache-2.0, so everything below is read from the
source at commit `5dc9490bb35f9729ef2c95d00a19ccd30c26339c` (2026-05-22 07:02:20
-0700), github.com/Aider-AI/aider, plus Aider's own in-repo documentation
(`aider/website/docs/**`, published at aider.chat/docs). Paths are relative to
that repo root.

Aider is **not** account-gated: it takes provider configuration through four
concrete channels (CLI flag, environment variable, `.env` file, YAML config
file) plus a per-model settings file, and it reaches any provider litellm
supports. The channel matrix is the first section below.

## The configuration channels Aider accepts, and how a provider is set through each

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| 1. Model selection (the primary channel) | `--model <provider>/<model>` uses litellm's provider namespace, so any litellm-supported provider is reachable: `openai/gpt-...`, `anthropic/claude-...`, `gemini/...`, `openrouter/...`, `deepseek/...`, `bedrock/...`, `vertex_ai/...`, `ollama/...`, `ollama_chat/...`, `lm_studio/...`, or a custom `some-provider/my-model` combined with extra_params. | The provider is chosen by the model string, not by a provider block. | `aider/args.py:52-58` (`--model`); `aider/models.py:985-1014` (kwargs built from `self.name`); `aider/website/docs/config/adv-model-settings.md` |
| 2. API keys — env var | `<PROVIDER>_API_KEY` in the environment, e.g. `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, `DEEPSEEK_API_KEY`. | Any provider is reachable with one env var. | `aider/website/docs/config/api-keys.md` ("You can set API keys in environment variables") |
| 3. API keys — `.env` file | Same names in `.env`; searched in home dir, git root, cwd, or the `--env-file` path, loaded with `load_dotenv(..., override=True)`. | Keys can live in the repo. | `aider/main.py:361-387`; `aider/website/docs/config/dotenv.md` |
| 4. API keys — CLI | `--openai-api-key`, `--anthropic-api-key`, or `--api-key provider=key` (which sets `PROVIDER_API_KEY` in the environment). | Highest-priority key source for those two providers. | `aider/main.py:604-618`; `aider/args.py:69-79`; `aider/website/docs/config/api-keys.md` |
| 5. API keys — YAML config | `openai-api-key:` and `anthropic-api-key:` are the **only** two keys allowed in `.aider.conf.yml`; every other key must come from env/`.env`. | A written config file can carry those two keys and no others. | `aider/website/assets/sample.aider.conf.yml` ("Note: You can only put OpenAI and Anthropic API keys in the YAML config file"); `aider/website/docs/config/api-keys.md` |
| 6. Custom base URL | `--openai-api-base <url>` sets `OPENAI_API_BASE` for the process; any provider's base URL can be set the same way with `--set-env <PROVIDER>_API_BASE=<url>` (or in `.env`). | Every litellm provider with an `api_base` parameter becomes configurable. | `aider/main.py:619-622`; `--set-env` at `aider/main.py:591-598` |
| 7. Per-provider arbitrary parameters | `.aider.model.settings.yml` entries carry `extra_params`, deep-merged into the litellm call; the special model name `aider/extra_params` applies to all models. | Extra headers, timeouts, `num_ctx`, provider quirks all route through here. | `aider/models.py:405-423`, `aider/models.py:1010-1014`; `aider/website/docs/config/adv-model-settings.md:89-118` |
| 8. Per-model metadata | `.aider.model.metadata.json` (JSON5) registers context-window/cost metadata for models Aider does not know; merged with the bundled resource and litellm's catalogue. | Unknown models behave like known ones. | `aider/main.py:390-410`; `aider/models.py:161-177` |
| 9. Env var per option | `auto_env_var_prefix="AIDER_"` means every CLI switch is also an env var (`AIDER_DARK_MODE`, `AIDER_MODEL`, …). | CI can configure Aider without a file. | `aider/args.py:33-45`; `aider/website/docs/config.md` |
| 10. Any-option YAML config | `.aider.conf.yml` carries every option Aider has. | The full config surface is one file. | `aider/website/docs/config/aider_conf.md` |

## Config resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| `.aider.conf.yml` search order | **home dir → git root → cwd**, loaded in that order; "Files loaded last will take priority". `--config <file>` loads only that one file and skips the search entirely. | The same key resolves differently per directory — a project-local config beats the user's global one. | `aider/main.py:464-479` (list built as CWD, git root, home, then `default_config_files.reverse()`); `aider/website/docs/config/aider_conf.md` |
| Precedence overall | command-line switches > `AIDER_*` env vars / `.env` > config files (later file wins). Documented as four equivalent ways to set an option. | Env can override the file; CLI can override env. | `aider/args.py:39-44` (`auto_env_var_prefix` + `default_config_files`); `aider/website/docs/config.md` |
| `.env` search order | home dir → git root → cwd → `--env-file`, each with `load_dotenv(override=True)`; `~/.aider/oauth-keys.env` is inserted at the front so later files override it. | OAuth-acquired keys can be overridden locally. | `aider/main.py:361-387`; `aider/website/docs/config/dotenv.md` |
| Model-settings search order | `.aider.model.settings.yml` in home dir → git root → cwd, plus `--model-settings-file`; later files win, and a later entry for the same model **replaces** all earlier settings for it. | Per-model behaviour can be overridden per project. | `aider/main.py:305-332, 335-358`; `aider/models.py:1101-1104`; `aider/website/docs/config/adv-model-settings.md` |
| Git-root guess can be corrected | Aider first guesses the repo root (`git.Repo(search_parent_directories=True)`) to find the config, then re-parses and, if the guess was wrong, **recurses into `main()` with the correct root**, re-doing the whole config resolution. | A file opened from a subdirectory can change which config file is read. | `aider/main.py:457-462, 730-735`; `guessed_wrong_repo` at `aider/main.py:69-90` |
| Model metadata refresh | litellm's `model_prices_and_context_window.json` is cached under `~/.aider/caches/` with `CACHE_TTL = 60*60*24` (24h) and fetched from raw.githubusercontent.com on expiry. | Context-window/pricing data can change under a running config. | `aider/models.py:161-177` |

## Malformed / unparseable config

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| A `yes:` line in a config file is special-cased | When argparse raises an `AttributeError` about `bool`/`object`/`has no attribute strip`, Aider scans the config files for a line starting with `yes:`, prints the guidance, and returns 1. Without a match it re-raises. | A specific, common YAML footgun is turned into a readable message instead of a traceback. | `aider/main.py:482-486`, `check_config_files_for_yes` at `aider/main.py:43-57` |
| Bad model-settings YAML aborts startup | `register_models` wraps any failure as `Error loading model settings from {file}: {e}` and `main` exits 1. | One bad entry kills the process rather than being skipped. | `aider/models.py:1105-1106`; `aider/main.py:350-351` |
| Bad model-metadata JSON aborts startup | `register_litellm_models` failure → `Error loading model metadata models: {e}` → exit 1. | Same. | `aider/main.py:408-409` |
| Missing/unset keys are warnings, not errors | `sanity_check_models` prints `Warning: {model} expects these environment variables` with per-key `Set`/`Not set`; the session continues. Only the *no model at all* case exits 1. | A partially configured provider still starts. | `aider/models.py:1167-1183`; `aider/main.py:1015-1029` |
| Unknown model names degrade | `Warning for {model}: Unknown context window size and costs, using sane defaults.` plus fuzzy matches; the session still runs. | Token accounting is approximate for unknown models. | `aider/models.py:1188-1200` |
| `--config` replaces discovery | With `--config`, only that file is read — the home/git-root/cwd search is skipped entirely. | Two config files cannot be combined. | `aider/args.py:789-797`; `aider/website/docs/config/aider_conf.md` |

## Retry and backoff

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Retry table is per-exception | `LiteLLMExceptions.get_ex_info` → `ExInfo(retry=...)`; retryable classes loop, non-retryable ones print the message and stop. | Retry policy is driven by the provider error class, not the status code. | `aider/exceptions.py:11-62, 119`; `aider/coders/base_coder.py:1468-1486` |
| Backoff starts at 0.125s and doubles | `retry_delay = 0.125`, doubled after each failed attempt. | Delays are 0.125, 0.25, 0.5, 1, 2, 4, 8, 16, 32 s. | `aider/coders/base_coder.py:1449, 1469-1471`; `aider/models.py:1046, 1072-1075` |
| Hard ceiling at 60s | `RETRY_TIMEOUT = 60` in `aider/models.py:26`; once the doubled delay exceeds it, `should_retry` becomes False and the error is surfaced. | At most ~9 retries per turn, then a hard stop. | `aider/models.py:26`; `aider/coders/base_coder.py:1470-1473` |
| No jitter | The backoff is pure doubling with no randomisation. | Two Aider instances retry in lockstep. | same |
| Context-window exhaustion short-circuits | `ContextWindowExceededError` sets `exhausted = True` and `break`s — no retry at all, then the token report. | Never retried, even though litellm may classify it retryably elsewhere. | `aider/coders/base_coder.py:1464-1466, 1543-1547` |
| Non-litellm exceptions abort the turn | Any other exception prints the traceback plus `{str(err)}` and returns; the loop does not retry. | Unknown failures are terminal for that turn. | `aider/coders/base_coder.py:1503-1508` |
| `simple_send_with_retries` (repo map / commit messages) | Same 0.125→60s doubling, but on give-up it returns `None` instead of raising. | Auxiliary model calls silently skip work rather than failing the turn. | `aider/models.py:1032-1083` |
| Same retry loop for streaming and non-streaming | `send()` yields through `show_send_output_stream` when `self.stream` is true; the retry wrapper is outside it, so a mid-stream failure restarts the whole request. | A partial answer is discarded and resent from scratch. | `aider/coders/base_coder.py:1444-1486, 1783-1808` |

## Timeouts and concurrency

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Default API timeout 600s | `models.request_timeout = 600`; injected as `kwargs["timeout"]` unless `extra_params` already set one. `--timeout <seconds>` overrides it. | A slow provider can hold a turn for 10 minutes. | `aider/models.py:28, 1020-1021`; `aider/main.py:530`; `aider/args.py:158-162` |
| Streaming on by default | `--stream` / `--no-stream` (`BooleanOptionalAction`, default True), and `ModelSettings.streaming = True` per model. | Token-by-token output; a stall shows as a stalled spinner, not an error. | `aider/args.py:323-327`; `aider/models.py:144` |
| No parallel model calls | The turn loop is strictly sequential: one `send()` at a time, and the retry loop blocks with `time.sleep`. | Effective concurrency is 1 request per process. | `aider/coders/base_coder.py:1444-1500` |
| Background threads | First-run imports load in a daemon thread; `--watch-files` starts a `FileWatcher`; `--copy-paste` starts a `ClipboardWatcher`. | Model calls and file watching overlap, but never two model calls. | `aider/main.py:1246-1250, 1160-1170` |
| Repo map / commit-message models | `main_model.commit_message_models()` and `weak_model` are separate `Model` instances sharing the same settings machinery. | The edit and the commit message can go to different providers. | `aider/models.py:1146-1161`; `aider/main.py:1035-1037` |
| Ollama-specific `num_ctx` | For `ollama`/`ollama_chat` models, Aider computes `num_ctx = int(token_count(messages) * 1.25) + 8192` and injects it. | The context window sent to Ollama is derived, not configured. | `aider/models.py:1012-1014` |
| DeepSeek-R1 message shape | `deepseek-reasoner` and `is_deepseek_r1()` flip messages to alternating roles before sending. | A provider-specific transform on the way out. | `aider/models.py:989-990, 1044-1045` |

## Provider key missing / invalid

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Missing keys: warning, session continues | Startup lists each expected env var with `Set`/`Not set`; the model still runs and the provider rejects the first call. | A mis-keyed setup fails at the first API call, not at startup. | `aider/models.py:1167-1179`; `aider/main.py:1015-1029` |
| No model at all: exit 1 | `select_default_model` returns falsy → `main` returns 1 (it may have already offered OpenRouter OAuth). | Nothing runs. | `aider/main.py:773-778` |
| `openrouter/` without a key | Warning + `offer_openrouter_oauth` device flow; on success prints `OpenRouter successfully connected.`, on failure exits 1. | OpenRouter is the only provider with a built-in OAuth path. | `aider/main.py:786-818` |
| GitHub Copilot token exchange | When `GITHUB_COPILOT_TOKEN` is set, Aider calls `https://api.github.com/copilot_internal/v2/token`, injects `Editor-Version: aider/{version}` and `Copilot-Integration-Id: vscode-chat`, and stores the resulting token as `OPENAI_API_KEY`. A non-200 or a missing `token` field raises `GitHub Copilot API request failed (Status: {code})\nURL: ...\nHeaders: ...\nJSON: ...` (Authorization redacted to a 5-char preview). | Copilot is reachable without an OpenAI key, through an env var only. | `aider/models.py:934-983, 1026-1036` |
| Bedrock / Vertex dependencies | `bedrock/` models require boto3 and `vertex_ai/` require google-cloud-aiplatform; Aider offers to pip-install them with `AWS Bedrock models require the boto3 package.` / `Google Vertex AI models require the google-cloud-aiplatform package.` | A cloud provider fails at dependency time, not key time. | `aider/models.py:1211-1224` |

## Streaming, rate limits, and state

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Rate limits are retried, not throttled | Aider has no client-side rate limiter or token bucket; `RateLimitError`/`RouterRateLimitError` are retry flags only. It never reads rate-limit headers. | The provider's own 429/Retry-After is what paces Aider; the header value is not honoured. | `aider/exceptions.py:48-53` (no header parsing anywhere in the retry path) |
| Retry budget is shared per turn | The counter is local to one `send_message` call, so a new user message resets it. | Long sessions get a fresh retry budget each turn. | `aider/coders/base_coder.py:1449` (`retry_delay = 0.125` inside `send_message`) |
| Input/output token pre-check | Before sending, `check_tokens` compares estimated tokens to `max_input_tokens` and offers `Try to proceed anyway?` | A too-large prompt is stopped locally (with an escape hatch) rather than burning a call. | `aider/coders/base_coder.py:1395-1416` |
| Chat/history files | `.aider.input.history`, `.aider.chat.history.md` (paths in `aider/args.py:272-275`), `.aider.tags.cache.v{CACHE_VERSION}`, `~/.aider/caches/` for litellm metadata. | Session state lives in the repo, next to the code. | `aider/args.py:270-300`; `aider/repomap.py:43` |
| Auto-commit | Edited files are committed automatically by `auto_commit`; `--dry-run` prints `Dry run enabled, skipping commit.` | An agentic run mutates git history unless git is off. | `aider/main.py:1091`; `aider/coders/base_coder.py:1606-1620` |
| `--no-git` mode | With `--no-git`, no repo map, no auto-commit, and no git-based config discovery. | Config search loses the git-root layer. | `aider/main.py:508-510, 708-710` |
| `.gitignore` self-healing | Aider can add its own scratch files to `.gitignore` and prints `Added {patterns} to .gitignore`; `--no-gitignore` skips it. | Repo hygiene is automatic. | `aider/main.py:182-206` |
| Analytics | Events are emitted on most exit paths (`analytics.event("exit", reason=...)`); `--analytics-disable` / `AIDER_ANALYTICS=false` turns it off, with `Analytics have been permanently disabled.` | Telemetry writes a marker file; useful to know when auditing. | `aider/main.py:534-536, 644-659` and `reason=` arguments throughout `main.py` |

## Not established

- Aider publishes no rate-limit header handling, no concurrency setting and no
  `Retry-After` parsing; none exists in the source, so those rows are "does not exist"
  rather than undocumented.
- litellm's own provider catalogue, per-provider `api_base` parameter names and its
  internal status→exception mapping are upstream of Aider and were not read here.
- `aider/commands.py` (slash commands such as `/model`, `/add`, `/drop`) and the
  clipboard/file watchers were skimmed for error strings only; their full behaviour is not
  itemised.
- No live run of `aider` was performed from this host.