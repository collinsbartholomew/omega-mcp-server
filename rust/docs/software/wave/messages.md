# Wave — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

All strings are verbatim `fmt.Errorf`/`errors.New` format strings from the Wave
source (`pkg/wconfig`, `pkg/aiusechat`, `pkg/wavebase`); Go verbs shown as written.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Config parse failure | `json syntax error at line %d, col %d: %v` | One config part is malformed; the app keeps running with that part missing | Fix the file at the reported line/col | waveterm `pkg/wconfig/settingsconfig.go` (`readConfigHelper`) |
| Config parse, trailing comma | `json syntax error at line %d, col %d: probably an extra trailing comma: %v` | Same, with the trailing-comma hint | Remove the comma | waveterm `pkg/wconfig/settingsconfig.go` (`isTrailingCommaError`) |
| OpenAI backend error | `openai %s: %s` (HTTP status line, then the provider's `error.message`) | Any non-200 or non-SSE response on the Responses API | The prefix identifies the backend | waveterm `pkg/aiusechat/openai/openai-backend.go` |
| OpenAI unparseable error body | `openai %s: %s` with the raw body truncated to 120 chars | The error body was not `{error:{message}}` | Read the truncated text | waveterm `pkg/aiusechat/openai/openai-backend.go` (`TruncateString(..., 120)`) |
| OpenAI retry log | `openai rejected reasoning summary for model %s, retrying without it` | 400 caused by a reasoning summary; one silent retry | Nothing — automatic | waveterm `pkg/aiusechat/openai/openai-backend.go` (`log.Printf`) |
| Anthropic backend error | `anthropic %s: %s` | Same for the Anthropic Messages API | Prefix identifies the backend | waveterm `pkg/aiusechat/anthropic/anthropic-backend.go` |
| Anthropic empty body | `anthropic %s: unknown error` | Non-200 with an empty body | — | waveterm `pkg/aiusechat/anthropic/anthropic-backend.go` |
| Gemini typed error | `Gemini API error (%d): %s` | Body parsed as `{error:{code,message}}` | — | waveterm `pkg/aiusechat/gemini/gemini-backend.go` |
| Gemini untyped error | `API returned status %d: %s` (body truncated to 120) | Any other non-200 | — | waveterm `pkg/aiusechat/gemini/gemini-backend.go` |
| Stream truncation | `stream ended unexpectedly without completion` | EOF before a completion event | Re-run | waveterm `pkg/aiusechat/openai/openai-backend.go` (`AiMsgError`) |
| Client disconnect | `client disconnected` | Browser/SSE side vanished mid-stream | Keep partial text | waveterm `pkg/aiusechat/openai/openai-backend.go` |
| Cancellation | `request cancelled` | ctx cancelled | — | waveterm `pkg/aiusechat/gemini/gemini-backend.go` |
| Stream decode | `stream decode error: %v` | SSE frame could not be decoded mid-stream | Re-run | waveterm `pkg/aiusechat/gemini/gemini-backend.go` |
| Prompt blocked | `Content blocked: %s` | Gemini `promptFeedback.blockReason` | Rephrase | waveterm `pkg/aiusechat/gemini/gemini-backend.go` |
| Chunk parse (tolerated) | `gemini: failed to parse chunk: %v` | One SSE chunk was bad JSON — logged and skipped, not fatal | Non-fatal; stream continues | waveterm `pkg/aiusechat/gemini/gemini-backend.go` (`log.Printf`) |
| Unsupported API type | `unsupported API type: %s` | `ai:apitype` outside the supported set | Use `google-gemini`, `openai-responses`, `openai-chat`, `anthropic` | waveterm `pkg/aiusechat/usechat-backend.go` |
| Bad AI mode | `invalid AI mode: %s` | `ai:preset`/`waveai:defaultmode` names an unknown mode | Fix the mode name | waveterm `pkg/aiusechat/usechat-mode.go` |
| Missing Gemini fields | `ai:model is required` · `ai:apitoken is required` · `ai:endpoint is required` | The resolved AI mode lacks a required field | Complete the mode | waveterm `pkg/aiusechat/gemini/gemini-backend.go` |
| Bad endpoint | `invalid ai:endpoint URL: %w` | Endpoint not parseable | Fix it | waveterm `pkg/aiusechat/gemini/gemini-backend.go` |
| Bad proxy | `invalid proxy URL: %w` | `ai:proxyurl` unparseable | Fix it | waveterm `pkg/aiusechat/aiutil/aiutil.go` |
| Session mismatch | `chat not found: %s` · `API type mismatch: chat has %s, chatOpts has %s` · `model mismatch: chat has %s, chatOpts has %s` · `API version mismatch: chat has %s, chatOpts has %s` · `cannot continue with a different model, model:%q, cont-model:%q` | A continuation did not match the stored chat's shape | Resume consistently | waveterm `pkg/aiusechat/openai/openai-backend.go` |
| Message type mismatch | `expected OpenAIChatMessage, got %T` (and anthropic/gemini variants) | Stored message is the wrong native type | Session corruption | waveterm `pkg/aiusechat/openai/openai-backend.go`, `anthropic-backend.go`, `gemini-backend.go` |
| Tool failure | `tool not found` · `failed to parse tool arguments: %v` | A model-called tool is unregistered or its args are invalid | Register the tool | waveterm `pkg/aiusechat/aiutil/aiutil.go` |
| Attachment validation | `unsupported URL protocol in file part: %s` · `file part missing both url and data` · `text/plain file part missing data` · `dropping text/plain file with URL (must be fetched and converted to data)` · `failed to decode data URL for text/plain: %w` | Attachment shape invalid | Send data: or http(s) URLs, or bytes | waveterm `pkg/aiusechat/aiutil/aiutil.go` |
| SSE setup (gemini) | `failed to setup SSE: %w` | SSE handler initialization failed | Restart the chat | waveterm `pkg/aiusechat/gemini/gemini-backend.go` |
| Web search logging | `gemini: web search queries executed: %v` (dev mode only) | Grounding metadata present | Diagnostic only | waveterm `pkg/aiusechat/gemini/gemini-backend.go` (`wavebase.IsDevMode()`) |
| AI mode watcher | `AI mode config watcher initialized` (log) | `InitAIModeConfigWatcher` ran once | Diagnostic | waveterm `pkg/aiusechat/usechat-mode.go` |
| Missing env var at startup | `WAVETERM_CONFIG_HOME not set` / `%s not set` (`CacheAndRemoveEnvVars`) | The launcher did not export the config/data home vars; the process errors out at startup | Re-launch through the app launcher | waveterm `pkg/wavebase/wavebase.go` (`CacheAndRemoveEnvVars`) |

## Not established

- **UI-facing message text.** The messages above are the error values the Go
  backend produces; how each is rendered in the webview (titles, markdown, retry
  affordances) lives in the frontend bundle, which was not fetched.
- **`openaichat` backend error strings** (the OpenAI Chat Completions variant)
  were not individually fetched; only its backend wiring in `usechat-backend.go`.