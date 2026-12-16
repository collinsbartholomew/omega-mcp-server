# CHUTES — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Chutes publishes no error-message catalogue: its error-handling guide gives a
status→action table and instructs the caller to "Read the HTTP status and response
body before retrying" and, for `429`, to "Read the detail"
(`/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt`,
`https://chutes.ai/docs/guides/error-handling/`). The verbatim strings below are
the ones its guides do print; everything else is unestablished.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `503` (custom chute, developer-authored) | `{"detail": "Model is not ready"}` (from `raise HTTPException(status_code=503, detail="Model is not ready")`) | A private chute's own readiness guard: the model has not finished loading. | Retry with backoff; for your own chute, load resources in the startup hook before accepting traffic. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (guides/error-handling "Return errors from your chute") |
| `503` (custom chute health endpoint) | `{"detail": "Not ready"}` | The health endpoint returns 503 until the startup hook completes; a chute that sets `self.ready = False` reports not-ready during startup and again while closing resources. | Wait for readiness; poll the health endpoint rather than the inference path. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (guides/error-handling "Check readiness") |
| `400` (custom chute, developer-authored) | `{"detail": "Unsupported input"}` | The chute's own validation rejected the input (the example maps `ValueError` to 400). | Fix the input; do not retry. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (guides/error-handling) |
| `500` (custom chute, developer-authored) | `{"detail": "Inference failed"}` | The chute's handler caught a generic exception. The guide also directs developers to keep public error messages free of stack traces and secrets, so the body carries no detail. | Read the chute's logs (`chutes startup-logs YOUR_CHUTE_ID --latest`) rather than the body. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (guides/error-handling; help/troubleshooting) |
| Any status, body-shaped error | `{"status": 401}` returned **with** a normal JSON `200` body | A chute that returns a status field instead of raising `HTTPException` — "Returning `{"status": 401}` alone still returns a normal JSON body." | Inspect the response body for a status field before trusting the HTTP status. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (guides/error-handling "Return errors from your chute") |
| Model endpoint reply, `200` with a JSON error inside | An error object inside the response body of a successful call | "Some custom chutes return an error inside an HTTP 200 response." | Check the operation's documented response format; for media endpoints check `Content-Type` — errors may arrive as JSON instead of the image/audio/video file. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (guides/error-handling) |
| `429` | Unpublished — the guides only say the response carries a "detail" to read | Rate/concurrency limit or a chute quota ceiling. | Read the detail, reduce rate or concurrency, or resolve the quota; wait before retrying. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (guides/error-handling; troubleshooting) |
| `401` | Unpublished | The Bearer key is missing or inactive, or a website password was sent instead of an API key. | Use an active invocation key from Access. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (help/troubleshooting; agents/connect) |
| `404` | Unpublished | Wrong model ID, or the client base URL already ends in `/chat/completions`. | Use the exact model ID and drop the duplicated path segment. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (agents/connect troubleshooting) |
| `402` | Unpublished | Caller balance or, for a private chute, the owner's balance. | Check both accounts in Billing. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (guides/error-handling; troubleshooting) |
| Claude Code on Chutes, `503`/`429` | "The model has no free capacity" | No replica of that model has a free slot. | Claude Code retries by itself; switching to another model or pool member also works. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (`https://chutes.ai/agents/claude/` troubleshooting) |
| Claude Code on Chutes, auth | `Backend Error … Invalid token` | The key is not reaching the endpoint: `ANTHROPIC_AUTH_TOKEN` is wrong/inactive or `ANTHROPIC_API_KEY` is still set (the endpoint does not read `x-api-key`). | Hold an active Chutes key in `ANTHROPIC_AUTH_TOKEN` and leave `ANTHROPIC_API_KEY` unset. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (`https://chutes.ai/agents/claude/`) |

## Not established

- **The verbatim text of every platform-generated error body** (`400`, `401`, `402`, `403`, `404`, `422`, `429`, and any 5xx on the shared inference path). Checked: the whole `chutes-llms-full.txt` capture — the only printed bodies are the developer-authored examples above and the `{"status": 401}` anti-pattern. An authenticated probe is required.
- **Any error-code field** (an OpenAI-style `error.code`/`error.type`, or a `x-ratelimit-*` header). Neither appears anywhere in the capture.