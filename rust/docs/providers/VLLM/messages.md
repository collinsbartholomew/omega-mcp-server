# VLLM — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

vLLM's docs print exactly two complete error bodies — the `/health_generate` 503
and the elastic-EP scaling 503 — plus structural rules (the `NotFoundError`
name and its 256-character truncation). Those are quoted verbatim below.
Everything else in the captured docs describes causes, not strings; uncaptured
bodies are listed in "Not established" rather than invented.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `503` (readiness probe) | `{"status": "not_ready", "reason": "probe_timeout", "message": "...", "engine_ranks": [1], "timeout_s": 20.0}` | `/health_generate` reporting that the server cannot currently serve generation. The documented `reason` values: `engine_dead` ("An engine process has died"), `sleeping` ("An engine rank is sleeping or paused, e.g. during a weight sync"), `probe_timeout` ("An engine rank did not answer in time. Its busy loop is blocked, e.g. in a hung collective, or a single step is taking longer than the timeout"), `probe_failed` ("The GPU probe on an idle engine rank raised an error"). | Branch on `reason`: `sleeping`/`probe_timeout` are transient operational states; `engine_dead`/`probe_failed` need the operator. A busy engine rank is reported ready without extra GPU work, so the probe itself does not add load to a busy server. | `https://docs.vllm.ai/en/latest/serving/openai_compatible_server/` (fetched 2026-12-13; captured at `/home/omega/.cache/docs/vllm-serving-readme.md`, "Generation readiness check") |
| `503` (elastic-EP scaling) | `{"error": ...}` — "While elastic EP is scaling, the server answers every request, including `/health_generate`, with a 503 and an `{"error": ...}` body instead." | The server is mid-scaling-operation; every request, readiness checks included, gets the same 503 shape. | Ride out the scaling window; do not interpret it as a per-request fault or a capacity limit. | `https://docs.vllm.ai/en/latest/serving/openai_compatible_server/` (Elastic Expert Parallelism, via `/home/omega/.cache/docs/vllm-serving-readme.md`) |
| `404` (unknown model) | A `NotFoundError` whose message "includes at most the first 256 characters of the requested model name, followed by `...` when truncated, to bound its size in responses and error logs. Model lookup still uses the complete name." | The exact model id is not served. | Compare against the served model list; a truncated name in the message is a size bound — do not conclude the platform truncated the lookup. | `https://docs.vllm.ai/en/latest/serving/openai_compatible_server/` (fetched 2026-12-13; captured at `/home/omega/.cache/docs/vllm-oai.md`, "Model-not-found errors") |
| `400` (validation) | No verbatim body printed; documented causes: the `/v1/responses` `input`-list validation "may include several details for that item"; reserved `chat_template_kwargs` keys; over-limit batches ("Larger batches receive HTTP 400 before any conversation is preprocessed"). | The request failed validation before inference. | Fix the payload per the listed causes; the multi-detail error may enumerate several problems in one item. | `https://docs.vllm.ai/en/latest/usage/security/` (fetched 2026-12-13; captured at `/home/omega/.cache/docs/vllm-security.md`) · batch limit at `/home/omega/.cache/docs/vllm-oai.md` |
| `403` (scale-out disabled) | "returns HTTP 403 with instructions to enable it" — the body carries the enabling instructions. | `/inference/v1/generate` was called without `--enable-scale-out` (and not in `--tokens-only` mode). | Follow the instructions in the body (enable the flag or the mode); not a per-request fix. | `https://docs.vllm.ai/en/latest/usage/security/` |

## Not established

- **The verbatim text of the 401 body.** The docs describe the bearer-token requirement and the prefix scope but print no body. Checked: `/home/omega/.cache/docs/vllm-security.md` ("API Key Authentication Limitations").
- **The shape of the "retryable error" returned while checkpoint-prepared** and of errors during the checkpoint/restore 400/500 paths. Checked: `/home/omega/.cache/docs/vllm-serving-readme.md` (Process Checkpoint APIs) — causes and codes are documented, bodies are not.
- **Streaming and mid-stream error events.** Not covered by the captured pages. Checked: the three captured vLLM pages.
- **Any live capture.** No vLLM server was run from this host in this pass; every string above is from the documented pages (fetched 2026-12-13, re-verified 2026-12-14).

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.