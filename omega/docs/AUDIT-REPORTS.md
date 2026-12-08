# Audit reports (verbatim, from the Crush session database)

This file consolidates every substantive sub-agent report produced while building Omega. It is generated from the Crush session database so the original findings are preserved; remediation status is tracked in IMPLEMENTATION-LOG.md and the todo list.

| # | Label | UTC | Model |
|---|-------|-----|-------|
| 1 | mindy-verify-special-model-contexts | 2026-11-25 18:54 |  |
| 2 | bianca-verify-guard-riva-contexts | 2026-11-25 19:25 |  |
| 3 | joakim-search-47e22b | 2026-12-06 12:57 |  |
| 4 | nancy-search-4d318c | 2026-12-07 08:59 |  |
| 5 | benedict-search-39a821 | 2026-12-07 09:20 |  |
| 6 | chuck-search-87e515 | 2026-12-07 11:28 |  |
| 7 | athena-autosvc-core | 2026-12-07 12:31 |  |
| 8 | cleo-autosvc-writers | 2026-12-07 12:31 |  |
| 9 | mateus-xplat-plan | 2026-12-07 13:15 |  |
| 10 | candy-perf-audit | 2026-12-07 13:37 |  |
| 11 | xochitl-bug-audit | 2026-12-07 13:46 |  |
| 12 | roberto-config-audit | 2026-12-07 13:50 |  |
| 13 | Cross-build and install binary | 2026-12-07 13:56 |  |
| 14 | Final build, crossbuild, install, lint settings | 2026-12-07 14:05 |  |
| 15 | boris-research-codex | 2026-12-07 14:50 |  |
| 16 | javier-research-hermes | 2026-12-07 14:52 |  |
| 17 | geraldo-research-antigravity | 2026-12-07 15:02 |  |
| 18 | Verify Crush auth works after stale-provider cleanup | 2026-12-07 15:33 |  |
| 19 | Cross-build, install, verify capability flags and docs | 2026-12-07 16:01 |  |
| 20 | maria-audit-bridge-gemini | 2026-12-07 16:33 |  |
| 21 | cindy-audit-bridge-rotation | 2026-12-07 16:39 |  |
| 22 | betty-audit-tiers | 2026-12-07 16:42 |  |
| 23 | candice-audit-memory | 2026-12-07 16:42 |  |
| 24 | celeste-audit-updater | 2026-12-07 16:42 |  |
| 25 | joakim-audit-bridge-http | 2026-12-07 16:46 |  |
| 26 | freddy-audit-limits | 2026-12-07 16:48 |  |
| 27 | chuck-audit-writers-core | 2026-12-07 17:01 |  |
| 28 | karen-audit-writers-clients | 2026-12-07 17:05 |  |
| 29 | sarah-audit-mcp-tools | 2026-12-07 17:05 |  |
| 30 | sofia-audit-settings" | 2026-12-07 17:05 |  |
| 31 | andre-audit-credentials | 2026-12-07 17:26 |  |
| 32 | jacopo-audit-crossplatform | 2026-12-07 17:33 |  |
| 33 | Check cycle progress for deepinfra | 2026-12-07 18:08 |  |
| 34 | akiko-audit-docs | 2026-12-07 18:44 |  |

---

## 1. mindy-verify-special-model-contexts

*2026-11-25 18:54 UTC - unknown model*

## `nvidia/ai-synthetic-video-detector`

**Verdict: non-chat video-classification NIM. A Crush `--context-window` is inapplicable; do not invent a token value.**

NVIDIA’s hosted catalog contains the exact ID at  
https://integrate.api.nvidia.com/v1/models

> `{"id":"nvidia/ai-synthetic-video-detector","object":"model","created":735790403,"owned_by":"nvidia"}`

NVIDIA’s public model card uses the shorter slug `synthetic-video-detector`:  
https://build.nvidia.com/nvidia/synthetic-video-detector.md

Supporting quotes:

> “The NVIDIA Synthetic Video Detection (SVD) model is designed to identify whether a given video is real or synthetic (AI-generated).”

> “**Architecture Type:** Vision Transformer (ViT)”

> “**Input Type(s):** Video”

> “The text output indicates a number per video frame (in the range [0,1]), where 0 indicates a real video and 1 indicates a synthetic video.”

Thus, its text-formatted output is a classification score, not conversational generation.

The official NIM overview independently confirms the media/gRPC interface:  
https://docs.nvidia.com/nim/maxine/synthetic-video-detector/overview.md

> “The service consumes an input video and produces per-frame detection scores and an aggregated video-level probability…”

> “**gRPC front-end:** A bi-directional streaming gRPC API that accepts video bytes and streams detection results back to the client.”

There is no conversational token context to configure. Video-size/frame limits would be service/input limits, not an LLM token window.

## `nvidia/ising-calibration-1.5-31b`

**Verdict: a domain-specific scientific VLM, but nevertheless chat-compatible with a documented token context. `--context-window=262144` is applicable.**

Official NVIDIA model card:  
https://build.nvidia.com/nvidia/ising-calibration-1.5-31b.md

It is not a general-purpose chat model:

> “NVIDIA-Ising-Calibration-1.5-31B-BF16 is a dense multimodal vision-language model built on Gemma 4 31B. It analyzes quantum computing calibration experiment plots and generates structured technical text…”

But it does autoregressively generate text from text/image prompts:

> “**Network Architecture:** Integrated vision processing for experiment plot images combined with a Gemma 4 31B dense language model for autoregressive text generation.”

The exact advertised model context is:

> “**Context Length:** 262,144 tokens”

NVIDIA’s official model configuration corroborates this under `text_config`:  
https://huggingface.co/nvidia/Ising-Calibration-1.5-31B-BF16/raw/main/config.json

> `"max_position_embeddings": 262144`

### Chat interface and separate output limit

Official hosted API reference:  
https://build.nvidia.com/nvidia/ising-calibration-1.5-31b/apireference.md

> “## POST /chat/completions”

> “Invokes inference using the model chat parameters.”

Its request example uses the exact ID:

> `"model": "nvidia/ising-calibration-1.5-31b"`

The schema describes `messages` as:

> “A list of messages comprising the conversation so far.”

The **generated-output** setting is separate from the 262,144-token model context. The hosted API schema specifies for `max_tokens`:

> `"maximum": 32768`

> `"description": "The maximum number of tokens that can be generated."`

> `"default": 32768`

The model card also recommends task-specific output settings:

> “Suggested inference settings use temperature=0.2, zero-shot max_tokens=8192, and ICL max_tokens=32767.”

Therefore:

- **Model context for Crush:** **262,144 tokens**.
- **Hosted API generated-output maximum/default:** **32,768 tokens**.
- **8,192 zero-shot / 32,767 ICL:** suggested `max_tokens` output settings, **not** context-window values.
- Its scientific specialization does not make `--context-window` inapplicable; unlike the video detector, it exposes an OpenAI-compatible conversational endpoint and has an explicit token context.

## 2. bianca-verify-guard-riva-contexts

*2026-11-25 19:25 UTC - unknown model*

### `nvidia/llama-3.1-nemoguard-8b-topic-control`

- **NIM context window: `131072` tokens.** This is NVIDIA’s advertised model context length, not a maximum-output allowance.
- **Maximum output: UNVERIFIED.** The API schema supplies a **default** of 1,024 `max_tokens`, but no numeric `maximum`; therefore 1,024 must not be reported as the model’s maximum output.

**Source:**  
https://build.nvidia.com/nvidia/llama-3_1-nemoguard-8b-topic-control/modelcard

**Supporting metadata:**
```json
"specifications": {
  "contextLength": 131072,
  "parameters": 8030261248,
  "inputModalities": ["Text"],
  "outputModalities": ["Text"]
}
```

The same page’s request schema says:

```json
"max_tokens": {
  "type": "integer",
  "minimum": 1,
  "title": "Max Tokens",
  "description": "The maximum number of tokens to generate in any given call. Note that the model is not aware of this value, and generation will simply stop at the number of tokens specified.",
  "default": 1024
}
```

There is no `maximum` property in that schema.

---

### `nvidia/llama-3.1-nemotron-safety-guard-8b-v3`

- **NIM context window: `8192` tokens.**
- **Maximum output: UNVERIFIED.** The official NIM page does not publish a numeric output-token ceiling or a `max_tokens` schema field.
- **Separate checkpoint architecture setting: `131072` positional embeddings.** This Hugging Face config value is **not** the advertised context for this NIM deployment and should not replace the NIM value of 8,192.

**Primary NIM source:**  
https://build.nvidia.com/nvidia/llama-3_1-nemotron-safety-guard-8b-v3/modelcard

**Supporting metadata and model-card text:**
```json
"specifications": {
  "contextLength": 8192,
  "parameters": 8030261248,
  "inputModalities": ["Text"],
  "outputModalities": ["Text"]
}
```

> “Other Input Properties: Context length up to 8K.”

**Official NVIDIA Hugging Face model card:**  
https://huggingface.co/nvidia/Llama-3.1-Nemotron-Safety-Guard-8B-v3/raw/main/README.md

Line 79 likewise states:

> “Other Properties Related to Input: Context length up to 8K.”

**Distinct underlying-checkpoint config:**  
https://huggingface.co/nvidia/Llama-3.1-Nemotron-Safety-Guard-8B-v3/raw/main/config.json

```json
"max_position_embeddings": 131072,
"rope_scaling": {
  "factor": 8.0,
  "high_freq_factor": 4.0,
  "low_freq_factor": 1.0,
  "original_max_position_embeddings": 8192,
  "rope_type": "llama3"
}
```

Thus, **8,192 is the verified value for the named NIM ID**; 131,072 is only the checkpoint’s positional-embedding configuration.

---

### `nvidia/riva-translate-4b-instruct-v2`

- **Model context window: `8192` tokens.**
- **Hosted NIM `max_tokens` ceiling: `4096` generated tokens per call**, with a default of 512. This is a generation-parameter limit, not the context window.
- **NVIDIA playground character budget: `2000` characters total across the system prompt and “Text to Translate” field.** This is a character-count constraint on the playground inference form, not an 8,192-token conversion.
- **API-wide per-request character limit: UNVERIFIED.** The official API message schema does not declare `maxLength`; the 2,000-character playground restriction should not automatically be represented as a universal API or self-hosted-NIM limit.

#### Context evidence

**Official NVIDIA Hugging Face config:**  
https://huggingface.co/nvidia/Riva-Translate-4B-Instruct-v2/raw/main/config.json

```json
"max_position_embeddings": 8192
```

**Official NVIDIA model card:**  
https://huggingface.co/nvidia/Riva-Translate-4B-Instruct-v2/raw/main/README.md

> “Launch a vLLM server using the below python command. In this example, we use a context length of 8k as supported by the model.”

Its serving command explicitly contains:

```text
--max-model-len 8192
```

**NVIDIA NIM model card:**  
https://build.nvidia.com/nvidia/riva-translate-4b-instruct-v2/modelcard

> “The model supports a context length of 8K tokens.”

#### Maximum-output evidence

**Source:**  
https://build.nvidia.com/nvidia/riva-translate-4b-instruct-v2/modelcard

```json
"max_tokens": {
  "default": 512,
  "description": "The maximum number of tokens to generate in any given call. Note that the model is not aware of this value, and generation will simply stop at the number of tokens specified.",
  "maximum": 4096,
  "minimum": 1,
  "title": "Max Tokens",
  "type": "integer"
}
```

The Hugging Face example’s `max_new_tokens=128` is only example code, not a model maximum.

#### Playground character-limit evidence

**Rendered playground:**  
https://build.nvidia.com/nvidia/riva-translate-4b-instruct-v2

It displays:

> “Character count for the system prompt is included in the inference call”

and, with the default 48-character system prompt:

```html
Characters used: 48
<textarea ... maxLength="1952"></textarea>
Characters used: 0/1952
```

**Official playground implementation:**  
https://build.nvidia.com/_next/static/chunks/1mj88f-nnx1dp.js

```javascript
message:"Character count for the system prompt is included in the inference call"
...
maxLength:2e3-ee.length
...
characters:Z?.length,maxLength:2e3-ee.length,prefix:"Characters used: "
```

Here `2e3` is exactly **2,000**, and `ee.length` is the system-prompt length. Therefore the playground allows **2,000 combined characters**, dynamically leaving `2000 − system_prompt_length` for translation text.

By contrast, the API schema on the model-card page defines message content without a character constraint:

```json
"content": {
  "description": "The contents of the message.",
  "title": "Content",
  "anyOf": [
    {"type": "string"},
    {"type": "null"}
  ]
}
```

## 3. joakim-search-47e22b

*2026-12-06 12:57 UTC - unknown model*

Based on my research of coarena.ai, here's a comprehensive analysis:

## (1) What it is
**coarena.ai** is a computer-use AI benchmark & model leaderboard, backed by Y Combinator. It provides a Model API that allows calling any model from your own code with a single key. The site describes itself as "Compare computer-use AI agents by blind preference, completion, speed, recovery and cost."

## (2) API base URL & endpoint paths
- **OpenAI-compatible base URL**: `https://coarena.ai/api/v1`
- **Anthropic-compatible base URL**: `https://coarena.ai/api`
- **Key endpoints**:
  - `POST /api/v1/chat/completions` — OpenAI-style chat completions
  - `POST /api/v1/responses` — OpenAI Responses API
  - `POST /api/v1/completions` — OpenAI legacy completions
  - `POST /api/v1/messages` — Anthropic-style messages
  - `GET /api/v1/models` — List available models (no key needed)
  - `GET /api/v1/limits` — Today's use and limits
  - `POST /api/v1/limits/requests` — Ask for higher limits
  - `DELETE /api/v1/limits/requests/current` — Withdraw an ask

**Example curl** (chat completions):
```
curl https://coarena.ai/api/v1/chat/completions \
  -H "Authorization: Bearer $COARENA_API_KEY" \
  -H "Content-Type: application/json" \
  -d '{"model": "claude-fable-5", "messages": [{"role": "user", "content": "Hello"}]}'
```

## (3) Authentication format
- **Header**: `Authorization: Bearer $COARENA_API_KEY`
- **Alternative**: `x-api-key` header
- **Environment vars**:
  - OpenAI SDKs: `export OPENAI_BASE_URL=https://coarena.ai/api/v1` + `export OPENAI_API_KEY=$COARENA_API_KEY`
  - Anthropic SDKs: `export ANTHROPIC_BASE_URL=https://coarena.ai/api` + `export ANTHROPIC_AUTH_TOKEN=$COARENA_API_KEY`
- **Key acquisition**: Create at `/account/api` — one key per account, lasts 30/90/365 days

## (4) Listing available models
**Endpoint**: `GET /api/v1/models`
**Response shape** (example field names):
```json
{
  "object": "list",
  "data": [
    {
      "id": "claude-fable-5",
      "object": "model",
      "created": 1234567890,
      "owned_by": "coarena",
      "type": "model",
      "display_name": "Claude Fable 5, Anthropic. Reads images.",
      "max_input_tokens": 1000000,
      "max_tokens": 1000000,
      "context_length": 1000000,
      "max_completion_tokens": 8192,
      "pricing": {"prompt": 0.001, "completion": 0.002},
      "list_pricing": {"prompt": 0.001, "completion": 0.002},
      "capabilities": [...],
      "aliases": []
    }
  ]
}
```

**Full model list** (33 models today includes): `claude-fable-5`, `claude-sonnet-5-5`, `gpt-6-1-sol`, `gemini-4-argon`, `grok-4-7`, `kimi-k3`, `mistral-large-3`, `nova-pro`, `qwen3-8-2-4t-a95b`, etc. Each model lists `context_length`, `max_tokens`, and whether it "Reads images."

## (5) Rate limits, pricing, context limits
- **Free tier**: Free models every day (Coarena pays); other models require credits
- **Credits**: Unlock every model; paid from balance; `GET /api/v1/credits` shows balance
- **Default limits**: 30 requests/minute per key, 2 concurrent calls per account
- **Daily limit**: 0.50 USD of model usage per account per UTC day on free models; can ask for more via `POST /api/v1/limits/requests` (e.g., `{"usd_per_day": 5}` to add $5/day)
- **Per-model limits**: Vary by model (output token limits differ)
- **Context limits**: Range from 128K to 1M tokens per model (e.g., `claude-fable-5`: 1M; `ministral-3-8b`: 128K; `qwen3-8-2-4t-a95b`: 262K)

## (6) Official docs URL
**https://coarena.ai/docs** — the main quick-start and reference page.

## (7) Tool calling / function calling and vision
- **Tool calling**: Supported via `tools` and `tool_choice` parameters in both `/api/v1/chat/completions` and `/api/v1/responses` endpoints. The OpenAPI spec notes: `tools` are accepted but "legacy functions are 400"; custom tools are sent as functions with unenforced grammar (`custom_tool:grammar_not_enforced`). The Anthropic `/api/v1/messages` endpoint supports `tools` (custom tools only).
- **Vision**: Many models support vision — the model list explicitly marks "Reads images/" for vision-capable models (e.g., `claude-fable-5`, `gpt-6-1-sol`, `gemini-4-argon`, `grok-4-7`, `kimi-k2-5`, `mistral-large-3`, `nova-pro`, etc.). Context limits for vision-capable models vary.

## Sources
- https://coarena.ai/docs — Model API quick-start, base URLs, auth, model list, limits, feedback
- https://coarena.ai/for-agents — Agent-focused API guide, free models, credits, limit requests
- https://coarena.ai — Main site and Y Combinator-backed description
- https://coarena.ai/api/openapi.json — Full OpenAPI spec with tool/function parameters and error shapes
- https://coarena.ai/developers — Detailed SDK configs (Codex, OpenAI Python/JS, Anthropic, Claude Code)

## 4. nancy-search-4d318c

*2026-12-07 08:59 UTC - unknown model*

## Token Harbor API Documentation Summary

Based on my research of Token Harbor's documentation, here are the details you requested:

### 1. API Base URL
**`https://tokenharbor.ai/v1`**

- Confirmed in the [Quickstart](/docs/getting-started/quickstart): "Base URL: `https://tokenharbor.ai/v1`"
- Confirmed in [Chat APIs](/docs/api/curl): All endpoints use `https://tokenharbor.ai/v1/chat/completions` and `https://tokenharbor.ai/v1/models`
- The [models listing endpoint](https://tokenharbor.ai/docs/api/models) states: `GET https://tokenharbor.ai/v1/models`

### 2. API Key Usage
**`Authorization: Bearer thk_live_…` header**

- From [Chat APIs](/docs/api/curl): "Auth header is `Authorization: Bearer thk_…`"
- curl example: `curl https://tokenharbor.ai/v1/models -H "Authorization: Bearer $TH_API_KEY"`
- Quickstart: "Format is `thk_live_…`" — keys look like `thk_live_…`
- Also supported: `x-api-key` header for Anthropic-compatible `/v1/messages` endpoint

### 3. FREE Models ($0 / free tier pricing)
Currently available free-tier model IDs (ending in `:free`):

| Model ID | Model Name | Notes |
|---|---|---|
| `mimo-v2.6-flash:free` | MiMo V2.6 Flash | **Still available** per Oct 2026 update |
| `deepseek-v4.1-flash:free` | DeepSeek V4.1 Flash | **Still available** per Oct 2026 update |

**Previously free (campaign ended):**
- `qwen3.8-flash:free` — Was a limited-time campaign; [per the Token Harbor blog (Oct 26, 2026)](https://tokenharbor.ai/blog/gpt-6-luna-vs-deepseek-v4-1-flash-glm-5-3-flash-qwen3-8-flash-and): "The free `qwen3.8-flash:free` route listed below was a limited-time campaign and has ended. Qwen3.8 Flash is now a paid model included with Agent Pass."

> **Note**: GLM 5.3 Flash and GPT-6 Luna are included with **Agent Pass** (starting from $0.99/month), not the free tier.

### 4. Endpoint to List Models
**`GET https://tokenharbor.ai/v1/models`**

- From docs: "One Universal Key gets you all of them — no per-vendor signup, no per-vendor balance to keep topped up."
- curl example provided in docs:
  ```bash
  curl https://tokenharbor.ai/v1/models \
    -H "Authorization: Bearer $TH_API_KEY"
  ```
- Returns JSON with model `id` fields (including the `:free` suffix for free-tier models)

---

## Sources
- [https://tokenharbor.ai/docs](https://tokenharbor.ai/docs) — Main documentation hub
- [https://tokenharbor.ai/docs/api/models](https://tokenharbor.ai/docs/api/models) — Models & pricing documentation
- [https://tokenharbor.ai/docs/api/curl](https://tokenharbor.ai/docs/api/curl) — Chat API examples with auth format
- [https://tokenharbor.ai/docs/getting-started/quickstart](https://tokenharbor.ai/docs/getting-started/quickstart) — Quickstart with base URL and key format
- [https://tokenharbor.ai/blog/gpt-6-luna-vs-deepseek-v4-1-flash-glm-5-3-flash-qwen3-8-flash-and](https://tokenharbor.ai/blog/gpt-6-luna-vs-deepseek-v4-1-flash-glm-5-3-flash-qwen3-8-flash-and) — Blog post confirming free model IDs and their status
- [https://tokenharbor.ai/models/free?category=free](https://tokenharbor.ai/models/free?category=free) — Free models listing page
- [https://x.com/TokenHarborAI/status/2103127899989754196](https://x.com/TokenHarborAI/status/2103127899989754196) — X post announcing 4 free models (note: qwen3.8-flash:free campaign has since ended)

## 5. benedict-search-39a821

*2026-12-07 09:20 UTC - unknown model*

Now I have all the information needed. Let me compile the comprehensive answer.

## Results

### Part 1: FREE Tier Usage Limits / Rate Limits

From **https://tokenharbor.ai/docs/api/rate-limits**:

**Free account rate limits:**
- **60 requests/minute** and **1,800 requests/hour** per account, shared across all API keys and all models
- **100 requests/minute** and **3,000 requests/hour** per IP address
- Image generation: **10 requests/minute** and **150 requests/hour**
- **Free promotional models have no extra per-model limit** — only the account limits above

**Free account request size limit:** up to **4 MB** (4,000,000 bytes)

From **https://tokenharbor.ai/docs/api/allowance**:

**Free-model 7-day allowance:**
- Tracked as `used_pct` (percentage) and `exhausted` flag
- `models` list shows which `:free` model ids your key can call right now
- `models_enabled` boolean — when `false`, calls to `:free` models are refused with `403`
- Pass allowance and free allowance share the same 7-day window (same `reset_at`)
- **No specific daily "allowance" in tokens** — it's a value-based percentage of the 7-day window
- Free promotional models share the account-level limits (60 RPM / 1,800 RPH) with no extra per-model limits

****:free models specifically** — The rate limits page states: "The free promotional models have no extra per-model limit — only the account limits above." So :free models share the same 60 requests/minute and 1,800 requests/hour account limits.

---

### Part 2: Model Capabilities

| Model | Reasoning/Thinking Toggle | Input Modalities | Source |
|-------|---------------------------|------------------|--------|
| **deepseek-v4-flash:free** | Not supported (not mentioned in model card) | **text only** (no image support) | https://tokenharbor.ai/models/deepseek-v4-flash:free |
| **deepseek-v4.1-flash:free** | Not supported (not mentioned in model card) | **text, image** | https://tokenharbor.ai/models/deepseek-v4.1-flash:free |
| **mimo-v2.5:free** | Not supported (not mentioned in model card) | **text, image** | https://tokenharbor.ai/models/mimo-v2.5:free |
| **mimo-v2.6-flash:free** | Not supported (not mentioned in model card) | **text, image** | https://tokenharbor.ai/models/mimo-v2.6-flash:free |

**Note on reasoning/thinking**: None of the four :free model cards mention a reasoning/effort toggle (e.g., `thinking`/`reasoning_effort` parameters). The model cards only list capabilities as "Long context, Multimodal" (or for deepseek-v4-flash:free, just "text" modality). While the base DeepSeek V4.1 model supports Thinking Mode per DeepSeek's own API docs, Token Harbor's :free versions do not expose a reasoning/effort toggle in their model cards or documented API parameters.

---

## Sources
- https://tokenharbor.ai/docs/api/rate-limits — Free tier rate limits (60 RPM, 1,800 RPH for free accounts)
- https://tokenharbor.ai/docs/api/allowance — Free-model 7-day allowance tracking
- https://tokenharbor.ai/models/deepseek-v4-flash:free — deepseek-v4-flash:free model card (text-only modalities)
- https://tokenharbor.ai/models/deepseek-v4.1-flash:free — deepseek-v4.1-flash:free model card (text+image, no reasoning toggle)
- https://tokenharbor.ai/models/mimo-v2.5:free — mimo-v2.5:free model card (text+image, no reasoning toggle)
- https://tokenharbor.ai/models/mimo-v2.6-flash:free — mimo-v2.6-flash:free model card (text+image, no reasoning toggle)

## 6. chuck-search-87e515

*2026-12-07 11:28 UTC - unknown model*

Subagent stopped early: it ran out of output tokens mid-response, so it never finished the task. Ask it to continue in smaller steps.

Its last output before stopping:

## 1️⃣  Exact `settings.json` schema for a **custom OpenAI‑compatible** LLM provider (e.g. `https://tokenharbor.ai/v1`)

The current official Zed documentation (section “OpenAI‑Compatible Endpoints”) gives the following JSON structure.  The top‑level key under `language_models` is the **provider name** you choose (here `my-provider`).  All of the fields that may appear in a provider entry are shown in the examples quoted from the docs.

```json
{
  "language_models": {
    "openai_compatible": {
      "my-provider": {
        "api_url": "https://example.com/v1",

        /* –‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑‑

## 7. athena-autosvc-core

*2026-12-07 12:31 UTC - unknown model*

# autosvc probing/planning core — report

All paths absolute under `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/`. No interfaces exist: providers are plain struct values enumerated from a hardcoded slice; the prober is a concrete struct constructed per provider.

## 1. Types & functions (file:line, signature)

### Provider definition / keys
- `internal/autosvc/config.go:13` — `type Provider struct { ID, Name string; Key string; KeyFile string; BaseURL string; Primary, Small string }`
- `internal/autosvc/config.go:37` — `type Config struct` (BaseURL, Interval, ModelListRefreshInterval, ProbeTimeout, ProviderTimeout, FullRerunInterval, ModelsTimeout, Concurrency, MaxProbeConcurrency, HealthyRecheckInterval, MediaRecheckInterval, OverloadCooldown, ProbingEnabled, ConfigDir, StateDir, ProviderDir, LockFile, StatusFile, GooseConfigDir, GooseProviderName, DeepaiEnabled, DeepaiAgentDir, DeepaiBaseURL, `Providers []Provider`, ModelFeed, KeyPool, Logging, MediaFix)
- `internal/autosvc/config.go:77` — `func DefaultConfig() (Config, error)` → `loadConfig(os.Getenv)`
- `internal/autosvc/config.go:82` — `func (c *Config) Validate() error` (requires global BaseURL https/http-localhost; ≥1 provider with non-empty `Key` at :127-137; error text hardcodes "NVIDIA_API_KEY_1/2/3" at :136)
- `internal/autosvc/config.go:158` — `func loadConfig(lookup func(string) string) (Config, error)`
- `internal/autosvc/config.go:349` — hardcoded 4 provider entries (see §2)
- `internal/autosvc/keyfile.go:9` — `func readKeyFile(path, varName string) (string, error)` (env-file parser: `export NAME=...`, quotes, trailing `#` comments)
- `internal/autosvc/keyfile.go:57` — `func loadProviderKey(provider Provider, logger *slog.Logger) (string, error)`; keyfile var name is **hardcoded `"NVIDIA_NIM_API_KEY"`** at :66
- `internal/autosvc/deepai.go:181` — `func deepaiKeys(p Provider) (ref, literal string, err error)`; `firstExportedVarName` at :239
- `internal/autosvc/files.go:19` — `acquireLock`, :47 `ensureStateDirs`, :66 `atomicWrite`, :106 `readLimited`

### Model discovery
- `internal/autosvc/probe.go:48` — `type Prober struct { client *http.Client; baseURL string; apiKey string; userAgent string; slots chan struct{}; overloads atomic.Int64 }`
- `internal/autosvc/probe.go:74` — `func NewProber(client *http.Client, baseURL, apiKey string) *Prober`
- `internal/autosvc/probe.go:137` — `type modelCatalog struct { IDs []string; ContextWindows map[string]int }`
- `internal/autosvc/probe.go:142` — `func (p *Prober) fetchModels(ctx) ([]string, error)`
- `internal/autosvc/probe.go:150` — `func (p *Prober) fetchModelCatalog(ctx) (modelCatalog, error)` — GET `{base}/models`; parses body into an anonymous struct at :167-172 that only reads **`id` + `context_window`** (NVIDIA key name). Tokenharbor's `context_length` / `reasoning` / `pricing` are dropped. `errNoModels` at :126.
- `internal/autosvc/probe.go:87` — `SetSlots`, :93 `Overloads()`, :98 `acquireSlot`, :110 `releaseSlot`, :128 `setHeaders` (Bearer)

### Per-model stored fields
- `internal/autosvc/state.go:29` — `type ModelState struct { Status ModelStatus; Type ModelType; ConsecutiveFailures int; CheckedAt time.Time; RetryCount int; NextRetry time.Time; MediaCheckedAt time.Time; ContextWindow int; ImageSupport, AudioSupport, VideoSupport string }` (JSON tags :30-40). **No reasoning, no price/free field.**
- `internal/autosvc/state.go:43` — `type ProviderState struct { UpdatedAt time.Time; Models map[string]ModelState }`
- `internal/autosvc/state.go:48` — `OKCount()`, :58 `OKIDs()`, :69 `sanitizeState(*ProviderState)`
- `internal/autosvc/state.go:252` — `imageSupportMap`, :262 `contextWindowMap`, :272 `applyContextWindows(state *ProviderState, windows map[string]int) int`, :287 `audioSupportMap`, :298 `videoSupportMap`, :310 `resolveMedia(id, support map[string]string) bool`
- `internal/autosvc/state.go:324` — `func buildAllowlistWithContext(provider Provider, available []string, imageSupport map[string]string, contextWindows map[string]int) []byte` — emits `model add` lines for `TypeChat` only; **hardcodes `--supports-images <bool> --max-attachments 0 --reasoning-effort max`** (:386/:388); `--context-window` from `contextWindowForModel`/advertised (:393-399); `--default-max-tokens` 32768/16384 for Primary/Small (:401-405); `model large/small` (:408-413)
- `internal/autosvc/state.go:423` — `visionKeywords`; :436 `modelSupportsVision(id string) bool` (name heuristic)
- `internal/autosvc/state.go:446` — `verifiedContextWindows map[string]int` (hardcoded NVIDIA model→window table); :470 `contextWindowForModel(id string) int`

### Probe execution / classification
- `internal/autosvc/probe.go:18` — `type Result int`; consts `ResultTransient, ResultOK, ResultDead, ResultAuth, ResultNotRouted, ResultOverloaded` (:20-29); `String()` :31
- `internal/autosvc/probe.go:205` — `func (p *Prober) probeOne(ctx, modelID string) Result`; :209 `probeTyped`
- `internal/autosvc/probe.go:223` — `func (p *Prober) probeChat(ctx, modelID string) Result` — tiny chat completion: `messages=[{user,"hi"}], max_tokens:16, stream:false` POST `{base}/chat/completions`; **this is exactly the "tiny chat completion" health probe already present**
- `internal/autosvc/probe.go:251` — `probeEmbedding`, :268 `probeRerank`, :288 `probeGenAI` (NVIDIA-only `/v1/genai/` on derived ai.api.nvidia.com host), :324 `doProbe(req) Result` (HTTP-status classifier incl. 503→`ResultOverloaded` w/ overload counter :377)
- `internal/autosvc/probe.go:398` — `type mediaResult struct{ supported, known bool }`; :405 `probeChatMedia(ctx, modelID, modality string) mediaResult` (image/audio/video via tinyPNG/tinyWAV/tinyMP4)
- `internal/autosvc/probe.go:501` — `type modelResult struct { id string; result Result; media map[string]mediaResult }`
- `internal/autosvc/probe.go:507` — `func (p *Prober) probeAll(...) (map[string]Result, bool)`; :520 `probeAllFull(ctx, ids, concurrency, mediaTargets) (map[string]Result, map[string]map[string]mediaResult, bool)`
- `internal/autosvc/modeltype.go:9` — `type ModelType string`; consts `TypeChat, TypeEmbedding, TypeRerank, TypeImage, TypeVideo, TypeAudio, Type3D, TypeUnknown` (:11-20)
- `internal/autosvc/modeltype.go:25` — `func classifyModel(id string) ModelType` (name-based, **NVIDIA-family keyword list**); :62 `isGenAI()`, :71 `genaiPath(id)`, :77 `genaiBaseURL(baseURL)` (NVIDIA host rewrite; for a non-NVIDIA base it just strips `/v1` and would misroute media probes — irrelevant for chat-only free models)

### Scheduling / backoff
- `internal/autosvc/plan.go:8` — consts `maxRetries=3`, `failureBackoffBase=5m`, `failureBackoffMax=60m`, `defaultHealthyRecheck=1h`
- `internal/autosvc/plan.go:23` — `func retryBackoff(retryCount int) time.Duration`
- `internal/autosvc/plan.go:37` — `type plan struct { Apply bool; Reason string; State ProviderState; Available []string; ObservedAvailable, PreviousAvailable int; StateDirty bool }`
- `internal/autosvc/plan.go:54` — `listedOK(prev ProviderState, models []string) []string`; :73 `backoffState(...)`; :100 `computePlan`; :104 `computePlanVision`; :113 `computePlanTimed(prev, models, results, media, now, recheck)` (drop-guard at :267-294; not-routed/auth exclusion at :296-316)
- `internal/autosvc/service.go:17` — `type Service struct`; :36 `func NewService(cfg Config, logger *slog.Logger) (*Service, error)`
- `internal/autosvc/service.go:64` — `probeSlotLimit(configured int) int`; :72 `providerPaused(providerID)`, :88 `pauseProvider(providerID, until)`; :95 `mediaCheckKey`, :103 `mediaCheckedAt`, :113 `recordMediaChecked`; :119 `loadLastFullRerun`, :135 `saveLastFullRerun` (file `{StateDir}/full-rerun.json`); :146 `resetRetryState`
- `internal/autosvc/service.go:157` — `func (s *Service) RunCycle(ctx context.Context) CycleReport` — **one goroutine per provider over `cfg.Providers`** (:169-215)
- `internal/autosvc/service.go:242` — `WriteAllowlists() error`; :281 `RunModelListRefresh(ctx)`; :292 `refreshProviderModelList(ctx, provider)`; :391 `runProvider(parent, cycleCtx context.Context, provider Provider, now time.Time, fullRerun bool) ProviderReport` — the full probe pipeline (key → paused? → fetchModelCatalog :425 → probeAllFull :475 → overload pause :481-488 → computePlanTimed :496 → applyContextWindows :531 → buildAllowlistWithContext :533 → validateRC :541 → write RC/state :554-577)
- `internal/autosvc/status.go:12` — `type ProviderReport`, :24 `type CycleReport`, :31 `ProviderStatus`, :41 `Status`, :50 `writeStatus`
- `internal/autosvc/cli.go:24` — `func Main(args []string) int`; :233 `runCommand(mode, cfg, logger)` (scheduler loop: model-list ticker `refreshC` + full-cycle `cycleC` timer, :284-355); :389 `RegisterCircuitBreakers`

### State persistence
- `internal/autosvc/state.go:105` — `func loadProviderState(cfg Config, provider Provider, logger) (ProviderState, string)` — sources in order: `{ProviderDir}/{id}.state.json` (:106), legacy `{ProviderDir}/{id}.status.tsv` (:118, `loadLegacyTSV` :131), `{ConfigDir}/{id}-models.rc` (:123, `loadRCModels` :179)
- `internal/autosvc/state.go:238` — `func saveProviderState(path string, state ProviderState) error` (atomic, 0600)
- `internal/autosvc/state.go:480` — `validateRC(content, providerID, expectedIDs) error`
- Per-provider artifacts: `<id>.state.json`, `<id>.status.tsv`, `<ConfigDir>/<id>-models.rc`, `{StateDir}/full-rerun.json`, `{StateDir}/status.json`, `{StateDir}/lock`

## 2. What must change to add "tokenharbor"

Providers are **not registered via any registry/interface**. There is no `Provider` interface, no `Registry` used by autosvc (the `internal/providers/registry` package is a separate media-model catalog used by the API/generation side, not imported by autosvc). Enrollment = append entries to a hardcoded slice; every consumer iterates `cfg.Providers`. NVIDIA identity is baked in at:
- `internal/autosvc/config.go:349-386` — the 4 hardcoded `Provider` literals (`nvidia1..nvidia4`, inline `nvapi-` keys, keyfiles `nim[2..4].env`, `BaseURL: cfg.BaseURL`, Primary/Small `nvidia/nemotron-3.5-...`)
- `internal/autosvc/config.go:191` — default `OMEGA_BASE_URL = https://integrate.api.nvidia.com/v1` shared by all providers
- `internal/autosvc/keyfile.go:66` — keyfile var name `NVIDIA_NIM_API_KEY` (hardcoded)
- `internal/autosvc/modeltype.go:77` — `genaiBaseURL` NVIDIA host mapping
- `internal/autosvc/config.go:136` — Validate's key error mentions NVIDIA; `config.go:252` goose default `nvidia_nim`; `deepai.go:70` deepai default base NVIDIA

Consumers of `cfg.Providers` (all automatically pick up new entries): `RunCycle` (`service.go:172`), `WriteAllowlists` (:244), `RunModelListRefresh` (:282), `runFeed` key pool (`cli.go:120-126`, `feed.KeyConfig{ID,Key,BaseURL}` at `internal/feed/keypool.go:45`), `WriteDeepaiModels` (`deepai.go:75`).

### Required changes (exact)
1. **`config.go:349`** — append 5 `Provider{ID:"tokenharbor1..5", Name, Key or KeyFile, BaseURL:"https://tokenharbor.ai/v1", Primary, Small}` entries. `Provider.BaseURL` is per-provider and already honored by `NewProber(s.client, provider.BaseURL, key)` (`service.go:300,412`), so a distinct tokenharbor URL works without new plumbing. Two gotchas:
   - `Config.Validate` (`config.go:82-156`) validates only the **global** `BaseURL`; add per-provider base-URL validation and relax the "hasKey" loop (`:127-137`) so tokenharbor keyfiles alone satisfy it.
   - `keyfile.go:66` hardcodes `NVIDIA_NIM_API_KEY`; add a per-provider keyfile var-name field (e.g. `KeyVar string` on `Provider`) or derive from `firstExportedVarName` (`deepai.go:239`).
2. **`probe.go:137` (modelCatalog) + `probe.go:150-200` (fetchModelCatalog)** — the only model-discovery entry point; extend the anonymous response struct (`:167-172`) to parse `context_length`, `reasoning{efforts,can_disable}`, `pricing{input_usd_per_1m,...}`. NVIDIA sends `context_window`; tokenharbor sends `context_length`, so the decoder needs both JSON keys (or a per-provider flag on `Prober`). The `Prober` currently knows only baseURL+key (`probe.go:48-55`), so either add a provider kind field to `Prober` or a parse hook.
3. **`state.go:29` (ModelState)** — optionally add `ReasoningEfforts []string` / `ReasoningDisableable bool` / `Free bool` fields if you want them persisted; then extend `sanitizeState` (`:69`), `buildAllowlistWithContext` (`:324`, replace the hardcoded `--reasoning-effort max` at :386/:388), `deepai.go:345-349` (`applyRCFlags` reasoning parsing) and `rcModelEntry` (`deepai.go:51-57`).
4. **No change needed for the health probe**: free tokenharbor chat models classify as `TypeChat` (`modeltype.go:25` default branch) and are probed by `probeChat` (`probe.go:223`) with the tiny chat completion. Caveat: media-type models would hit NVIDIA-only `probeGenAI`/`genaiBaseURL` (`probe.go:288`, `modeltype.go:77`); keep tokenharbor entries chat-only or add a probe-dispatch hook.

## 3. Free-vs-paid and modality/reasoning metadata flow

- **Free/paid: none exists.** "Free" is implicit — the endpoint's `/v1/models` listing *is* the free set; paid/preview models never appear, and `listedOK` (`plan.go:54-67`) drops stale entries. Comments at `plan.go:50-53`, `service.go:311,357` state this. No price field is read or stored anywhere in autosvc.
- **Modality:** name heuristic `classifyModel` (`modeltype.go:25`) + `modelSupportsVision`/`visionKeywords` (`state.go:423-444`), then probe-verified via `probeChatMedia` (`probe.go:405`) into `ModelState.ImageSupport/AudioSupport/VideoSupport` (`state.go:38-40`), rendered as `--supports-images`/`--max-attachments` in `buildAllowlistWithContext` (`state.go:385-389`) and as `input:["text","image"]` in deepai (`deepai.go:100-110`).
- **Reasoning:** only the hardcoded `--reasoning-effort max` flag (`state.go:386/:388`), parsed back into `rcModelEntry.Reasoning` (`deepai.go:345-349`) and emitted as `reasoning:true` in deepai models.json (`deepai.go:37,107`). No provider-supplied reasoning metadata is consumed.
- **Cleanest place for free-only selection from the live catalog:** filter inside/right after `fetchModelCatalog` (`probe.go:150`), because exactly two call sites feed every downstream path (state + allowlist): `runProvider` at `service.go:425` and `refreshProviderModelList` at `service.go:302-308`. Drop non-free IDs (all-zero pricing or `:free` suffix) from `modelCatalog.IDs` there — before `computePlanTimed`/`applyContextWindows` and before any state write — so `WriteAllowlists` (which rebuilds purely from persisted `ProviderState`, `service.go:242-274`) also stays free-only. Extend `modelCatalog` (`probe.go:137`) with `Free map[string]bool` (or parsed pricing) rather than persisting price in `ModelState`.

## 4. Env-var / config plumbing (`internal/autosvc/config.go`)

`loadConfig` reads (defaults in parens; min/max where clamped):
- `OMEGA_CONFIG_DIR` (default `$XDG_CONFIG_HOME/crush`, else `~/.config/crush`) :171
- `OMEGA_STATE_DIR` (default `$XDG_STATE_HOME/omega-auto-services`, else `~/.local/state/omega-auto-services`) :180
- `OMEGA_BASE_URL` (`https://integrate.api.nvidia.com/v1`) :189
- `OMEGA_INTERVAL_SECONDS` (10m, min 30s) :194
- `OMEGA_MODEL_LIST_REFRESH_SECONDS` (30s, min 5s) :198
- `OMEGA_PROBE_TIMEOUT_SECONDS` (15m, min 30s) :202
- `OMEGA_PROVIDER_TIMEOUT_SECONDS` (15m, min 30s) :206
- `OMEGA_FULL_RERUN_INTERVAL_SECONDS` (24h, min 1m) :210
- `OMEGA_MODELS_TIMEOUT_SECONDS` (1m, min 5s) :214
- `OMEGA_CONCURRENCY` (3, 1-64) :218
- `OMEGA_MAX_PROBE_CONCURRENCY` (6, 1-64) :222
- `OMEGA_HEALTHY_RECHECK_SECONDS` (1h, min 1m) :226
- `OMEGA_MEDIA_RECHECK_SECONDS` (6h, min 1m) :230
- `OMEGA_OVERLOAD_COOLDOWN_SECONDS` (2m, min 0) :234
- `OMEGA_PROBING_ENABLED` (true, bool) :238
- `OMEGA_GOOSE_CONFIG_DIR` (`~/.config/goose/custom_providers`) :246; `OMEGA_GOOSE_PROVIDER_NAME` (`nvidia_nim`) :250
- `OMEGA_DEEPAI_ENABLED` (true) :254; `OMEGA_DEEPAI_AGENT_DIR` (`~/.pi/agent`) :262; `OMEGA_DEEPAI_BASE_URL` (`https://integrate.api.nvidia.com/v1`) :272
- `OMEGA_MODEL_FEED_ENABLED/PORT/BASE_URL/AUTH_TOKEN/READ_TIMEOUT/WRITE_TIMEOUT` :278-288; `OMEGA_KEY_POOL_COOLDOWN/MAX_FAILURES` :291-295; `OMEGA_LOG_LEVEL/OUTPUT` :298-305; `OMEGA_MEDIA_FIX_*` :390-409
- Helpers: `envSeconds` :412, `envInt` :431

**No per-provider key env vars are read by autosvc.** Keys are inline constants (`config.go:353,362,371,380`) or keyfiles; `NVIDIA_API_KEY_1/2/3` are read only by the separate `internal/config/config.go` (API/worker) — the autosvc `Validate` message at `config.go:136` references them misleadingly. Adding tokenharbor keys means either more inline literals, a per-provider env-var plumbing convention, or keyfiles. There is no existing per-provider env-var mechanism to reuse.

## 8. cleo-autosvc-writers

*2026-12-07 12:31 UTC - unknown model*

## 1. Crush RC file generation (`*-models.rc`)

**Content builder**
- `func buildAllowlistWithContext(provider Provider, available []string, imageSupport map[string]string, contextWindows map[string]int) []byte` — `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/state.go:324` (emits `model add '<id>/<model>' --name ... --supports-images ... --max-attachments 0 --reasoning-effort max --context-window N [--default-max-tokens N]`, then `model large`/`model small` lines; non-chat models become `# type=` comments). Wrappers: `buildAllowlist` state.go:247, `buildAllowlistVision` state.go:320.
- `func validateRC(content []byte, providerID string, expectedIDs map[string]struct{}) error` — state.go:480 (parses generated content, every expected ID exactly once, correct `provider/` prefix).
- Helpers feeding it: `imageSupportMap(state ProviderState) map[string]string` state.go:252, `contextWindowMap(state ProviderState) map[string]int` state.go:262, `classifyModel` in `modeltype.go`, `contextWindowForModel(id string) int` state.go:470 (curated map state.go:446), vision heuristic `modelSupportsVision` state.go:436.

**Write sites (all `atomicWrite(path, content, 0o600)`; path always `filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc")`)**
- `(*Service).WriteAllowlists() error` — `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/service.go:242` (build+validate at :250/:257, path+write at :262–263; used by `write-rc`, no network).
- `(*Service).refreshProviderModelList(ctx, provider)` — service.go:292 (path+write at :372–373; fast 30s refresh tick).
- `(*Service).runProvider(...)` — service.go:391 (path+write at :532–554; full probe cycle).
- Output path source: `cfg.ConfigDir` from `OMEGA_CONFIG_DIR` else `$XDG_CONFIG_HOME|~/.config` + `/crush` — `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/config.go:171–178`; dir created/chmodded `0o700` by `ensureConfigDir` files.go:59 (called from `NewService` service.go:40).

**Atomic-write primitives** (`/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/files.go`)
- `func atomicWrite(path string, data []byte, perm os.FileMode) error` — files.go:66: temp `.omega-tmp-*` in same dir → `Chmod(perm)` → Write → Sync → Close → `os.Rename` → dir fsync. Missing parent dir = error (files_test.go:46).
- `func readLimited(path string, limit int64) ([]byte, error)` — files.go:106 (used for idempotency checks and all reads).
- `func ensureStateDirs(cfg Config) error` files.go:47, `ensureConfigDir` files.go:59 — both `MkdirAll` + `Chmod 0o700`.
- `func acquireLock(path string) (*fileLock, error)` files.go:19 (`flock` LOCK_EX|LOCK_NB, `ErrLockBusy` files.go:13). **Only `run/once` take the lock** (cli.go:242); `write-rc`/`write-deepai` do not.
- Modes: all files `0o600` (rc, state, status, models.json, auth.json, backups), all dirs `0o700`. Verified by `TestAtomicWrite` files_test.go:12 and `TestEnsureDirs` files_test.go:53.

## 2. deepai/pi writers (`/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/deepai.go`)

**Entry point:** `func WriteDeepaiModels(cfg Config, logger *slog.Logger) error` — deepai.go:61. Structure (mirror this):
1. Enable gate `if !cfg.DeepaiEnabled { return nil }` (:62); `cfg.DeepaiAgentDir` required (:65); base URL `cfg.DeepaiBaseURL` default `https://integrate.api.nvidia.com/v1` (:68–71). Config plumbing: `Config.DeepaiEnabled/DeepaiAgentDir/DeepaiBaseURL` config.go:62–64, env `OMEGA_DEEPAI_ENABLED|_AGENT_DIR|_BASE_URL` config.go:254–275 (agent dir default `~/.pi/agent`).
2. **Input = Crush RC files**: for each `p := range cfg.Providers`, `rcPath := filepath.Join(cfg.ConfigDir, p.ID+"-models.rc")` (:76), parsed by `func parseRCEntries(path, providerID string) ([]rcModelEntry, error)` (:292) — reads `model add '<id>/<model>' [flags]` lines via `splitShellTokens` (:374) and `applyRCFlags` (:333) honoring `--name`, `--context-window`, `--supports-images`, `--reasoning-effort`. Missing/empty RC → warn+skip (:79–88).
3. **Keys**: `func deepaiKeys(p Provider) (ref, literal string, err error)` (:181). KeyFile present → `firstExportedVarName(p.KeyFile)` (:239, first `export NAME=...`) gives `ref = "$NAME"` for models.json (no secret), and `readKeyFile(p.KeyFile, name)` (`/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/keyfile.go:9`, parses `export NAME='value'`) gives the literal for auth.json. Inline `p.Key` → used as both. Nothing is written to any env file.
4. **Build phase**: `map[string]deepaiProvider` + `map[string]json.RawMessage` creds (:73–121); models sorted by ID (:112); `api: "openai-completions"` const `deepaiAPI` (:32); structs `deepaiModel`/`deepaiProvider` (:34/:42. Refuse empty output (:122–124).
5. **auth.json merge**: `func writeDeepaiAuth(agentDir string, creds map[string]json.RawMessage, logger *slog.Logger) error` (:202) — read existing via `readLimited(8<<20)`, unmarshal to `map[string]json.RawMessage`, overwrite only owned keys, skip write if byte-identical (:219), `MkdirAll 0o700` (:223), `.bak` backup via `copyFile` (:412, itself `atomicWrite 0o600`), then `atomicWrite(path, out, 0o600)` (:231). Format: `{"<provider>": {"type":"api_key","key":"<literal>"}}`.
6. **models.json merge**: `loadDeepaiDoc(path) (map[string]json.RawMessage, error)` (:265) — raw top-level map so `$schema`/unknown keys survive; merge `doc["providers"]` (:136–150); `marshalDeepaiDoc` (:283) = `MarshalIndent("  ")` + trailing `\n`; idempotency compare `readLimited(64<<20)` (:157); backup (:164–168); `atomicWrite 0o600` (:169).
7. Never touches network, never deletes foreign providers/entries (tests deepai_test.go:177, :237).
8. **App settings are NOT written** — `~/.deepai-code/userdata/settings.json` (`providerInstances.pi`) is a documented manual step (AGENTS.md:77); deepai.go writes only `<agentDir>/models.json` + `<agentDir>/auth.json`.

## 3. CLI dispatch + service loop

- Binary: `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/cmd/auto-services/main.go:10` → `autosvc.Main(os.Args)`.
- `func Main(args []string) int` — `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/cli.go:24`. **No flag package anywhere** (grep for `"flag"`: none); only `args[1]` subcommand, everything else via env (`loadConfig(os.Getenv)` cli.go:36 → config.go:158).
- Subcommand set (cli.go:35): `run | once | status | feed | write-rc | write-deepai | media-fix`, plus `help|-h|--help` (cli.go:97). Unknown → usage+exit 2 (cli.go:100).
- Branches: `status` → `printStatus(cfg.StatusFile, os.Stdout)` cli.go:46; `feed` → `runFeed` cli.go:52; `media-fix` → `NewService`+`RunMediaFix` cli.go:59; `write-rc` → `NewService`+`service.WriteAllowlists()` cli.go:73–84; `write-deepai` → `WriteDeepaiModels(cfg, logger)` cli.go:85–91; everything else (`run`/`once`) → `runCommand` cli.go:92 → cli.go:233.
- `usage()` cli.go:106 (add new lines here).
- **`runCommand` (cli.go:233) order**: `NewService` (:234, creates dirs 0700) → signal ctx (:239) → `acquireLock(cfg.LockFile)` (:242) → **`WriteDeepaiModels` once at startup if `cfg.DeepaiEnabled`**, failure only logged (:248–252) → `once`: one `RunCycle` + `writeStatus` + `logReport` (:254–271) → `run` loop (:318–355): tickers `cfg.ModelListRefreshInterval` (default 30s, `RunModelListRefresh` :323–325), `cfg.Interval` (default 10m, `RunCycle` + `writeStatus` :336–347), `cfg.MediaFix.Interval` (:305, :326–335). Enable flags: `ProbingEnabled` (config.go:54, gates refresh/cycle channels :294–301), `DeepaiEnabled` (config.go:62), `MediaFix.Enabled`. **No writer runs per cycle** — deepai writes only at startup and via the subcommand.

## 4. Status/health reporting

`/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/status.go`:
- Types: `ProviderReport` (:12, in-memory, from `RunCycle`), `CycleReport` (:24), `ProviderStatus` (:31, JSON tags `name,total,available,observed_available,applied,reason,error`), `Status` (:41, `updated_at,providers{map[string]ProviderStatus},interval_seconds,next_probe_at,cycle_timed_out,duration_seconds`).
- `func writeStatus(cfg Config, report CycleReport, next *time.Time, now time.Time) error` (:50) → `MarshalIndent` + `\n` → `atomicWrite(cfg.StatusFile, data, 0o600)` (:79). `cfg.StatusFile = <StateDir>/status.json` config.go:347.
- `func printStatus(path string, w io.Writer) error` (:82): missing file → prints `no status yet`; else `json.Indent` pretty-print to stdout (cli.go:46).
- Writers log via `logReport(report, logger)` cli.go:358; a provider only appears in status if it produces a `ProviderReport` (i.e., is in `cfg.Providers` and goes through `RunCycle` — `CycleReport.Providers` built service.go:169–215).
- Separate HTTP health exists only for `feed` (`health.NewRegistry` cli.go:142–153, `/health` cli.go:160) — unrelated to status.json.

## 5. Smallest function set to add

**(a) `~/.config/crush/tokenharbor{1..5}-models.rc`**
- If tokenharbor endpoints are probed like NVIDIA: add 5 `Provider` entries (`ID: "tokenharbor1".."tokenharbor5"`) to `cfg.Providers` in `loadConfig` (config.go:349–386 pattern; env-driven keys) — then **zero new writer code**: `WriteAllowlists` (service.go:242), `runProvider` (:554) and `refreshProviderModelList` (:373) already emit `<ConfigDir>/<ID>-models.rc` for every provider.
- If RCs must be produced without being probe providers (static/curated): add `func WriteTokenharborAllowlists(cfg Config, logger *slog.Logger) error` (new file or deepai.go-style) that loops IDs `tokenharbor1..5`, builds `Provider{ID, Name, BaseURL}` ad hoc, sources model IDs (state via `loadProviderState` state.go:105 or hand-curated list), then reuses `buildAllowlistWithContext` (state.go:324) → `validateRC` (state.go:480) → `atomicWrite(filepath.Join(cfg.ConfigDir, id+"-models.rc"), content, 0o600)` — exactly service.go:250–263. Optionally `ensureConfigDir(cfg)` (files.go:59) first.

**(b) tokenharbor providers into `~/.pi/agent/models.json` + `auth.json`**
- Reuse, don't rewrite: `parseRCEntries` (deepai.go:292), `deepaiKeys` (deepai.go:181), `writeDeepaiAuth` (deepai.go:202), `loadDeepaiDoc`/`marshalDeepaiDoc` (deepai.go:265/:283), `copyFile` (deepai.go:412), `atomicWrite` (files.go:66).
- Add: `func WriteTokenharborPiModels(cfg Config, logger *slog.Logger) error` (mirror `WriteDeepaiModels` deepai.go:61 step-for-step, but iterate tokenharbor1..5 with their own base URL instead of the global `cfg.DeepaiBaseURL`), plus `Config` fields `TokenharborEnabled bool; TokenharborBaseURL string; TokenharborAgentDir string` (config.go:62–64 pattern, env parsing config.go:254–275 pattern). Alternatively, if tokenharbor providers are appended to `cfg.Providers` with per-provider base URLs, extend `WriteDeepaiModels`'s loop (:75) to use `p.BaseURL` instead of the single `baseURL` (:68) — smallest diff, but changes existing nvidia behavior unless guarded.

**(c) `~/.config/zed/settings.json` merge**
- New file `internal/autosvc/zed.go`: `func WriteZedSettings(cfg Config, logger *slog.Logger) error` following `writeDeepaiAuth`/`WriteDeepaiModels` structure: read via `readLimited` (files.go:106) into `map[string]json.RawMessage` (like `loadDeepaiDoc` deepai.go:265 but one level deeper: `language_models` → `openai_compatible` → `map[string]json.RawMessage`, since top-level-only raw maps won't preserve the nested siblings), merge only `openai_compatible.<name>`, detect no-change, `MkdirAll(filepath.Dir(path), 0o700)`, `.bak` via `copyFile` (deepai.go:412), `atomicWrite(path, out, 0o600)` (files.go:66). Model entries built from the same RC inputs via `parseRCEntries` (deepai.go:292) → structs with `api_url, api_key, custom_headers, available_models[]{name, display_name, max_tokens, max_input_tokens, max_output_tokens, context_window, supports_images, supports_thinking}` (`max_tokens` ← `--default-max-tokens`, `context_window` ← `rcModelEntry.ContextWindow`, `supports_images` ← `rcModelEntry.SupportsImage`). Key: literal (from `deepaiKeys` literal, deepai.go:181), since Zed has no env expansion. Path source: new `Config` field (e.g. `ZedSettingsPath`, default `filepath.Join(home, ".config", "zed", "settings.json")`) parsed in `loadConfig` beside config.go:262–275; gate with `ZedEnabled` like `OMEGA_DEEPAI_ENABLED` (config.go:254).

**(d) new CLI subcommand** (all in `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/cli.go`)
1. Add name to switch case at cli.go:35 (e.g. `"write-tokenharbor"` / `"write-zed"`).
2. Add a branch modeled on cli.go:85–91: `if command == "write-zed" { if err := WriteZedSettings(cfg, logger); err != nil { ...; return 1 } ; return 0 }` (no `NewService` needed unless you call `WriteAllowlists`).
3. Add usage line in `usage()` cli.go:106–115.
4. If it should run at daemon start: call it in `runCommand` beside cli.go:248–252 (inside the lock, failure logged as warning).

**Status extension for a new provider**: if tokenharbor providers are in `cfg.Providers`, they appear in `CycleReport.Providers` (service.go:169) → `Status.Providers` (status.go:62) automatically, no status.go change. For writer-only providers (zed), add an optional field to `Status` (e.g. `Writers map[string]WriterStatus \`json:"writers,omitempty"\`` status.go:41) populated in `writeStatus` (status.go:50); `printStatus` (:82) needs no change (it pretty-prints the whole document).

**Tests to mirror**: `deepai_test.go` (fixture `testDeepaiConfig` :11, RC writer :33, `TestWriteDeepaiModelsPreservesForeignProvidersAndSchema` :177, idempotency :226–234, error/no-write-on-malformed :280, disabled no-op :310), `files_test.go:12` (atomic write/mode/no-temp-leftovers), `helpers_test.go:253` `testConfig(t)`, `:344` `readFile`, `:353` `assertNoSecretInTree`, `:328` `bufferLogger`.

## 9. mateus-xplat-plan

*2026-12-07 13:15 UTC - unknown model*

# Implementation Plan: Cross-Platform `auto-services` (Linux / macOS / Windows)

**Important status caveat (verified):** during this investigation a concurrent editor (another agent/process) began implementing this same plan inside the repo. As of my final verification snapshot (**Mon 2026-12-07 14:11:22 WAT**), the lock split, Zed path resolver, `checkKeyPermissions` Windows skip, and the SQLite→modernc swap have **already landed and were verified by me** (`ALL_BUILDS_OK`, `CROSS_VET_OK`, `TEST_OK` — see §e). All paths below are absolute; line numbers are from the 14:11 snapshot and may drift while edits continue.

Repo: `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega`

---

## (a) Findings table

### 1. Unix-only code (verified by grep + cross-compilation)

| Location | Symbol | Problem |
|---|---|---|
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/files.go` (original, pre-14:03) :24, :26, :38 | `syscall.Flock`, `LOCK_EX\|LOCK_NB`, `LOCK_UN`, `EWOULDBLOCK`/`EAGAIN` | `GOOS=windows` build failed with exactly 5 errors: `undefined: syscall.Flock/LOCK_EX/LOCK_NB/LOCK_UN` (EWOULDBLOCK/EAGAIN *do* exist on Windows and were not flagged). `GOOS=darwin` built fine (BSD flock exists). **Fixed at 14:03:54** by `lock_unix.go`/`lock_windows.go` split; `files.go` no longer imports `syscall`. |
| `internal/autosvc/cli.go` :156, :257 (was :153, :254) | `signal.NotifyContext(..., os.Interrupt, syscall.SIGTERM)` | Compiles on Windows (cross-build confirmed) but `SIGTERM` is never delivered on Windows; shutdown relies on `os.Interrupt` (Ctrl+C). Acceptable as-is; optionally drop `SIGTERM` behind a build tag — low value. |
| `cmd/api/main.go` :30, `cmd/worker/main.go` :79 | `syscall.SIGTERM`/`SIGINT` in `signal.Notify` | Compile-clean on Windows (they compiled during the failing `GOOS=windows go build ./...` — only `files.go` errors were reported). Same semantic note as above. |
| `internal/autosvc/files.go` :88–:91 | `checkKeyPermissions` mode-bit check | Was `Perm()&0o077 != 0` → on Windows `os.Stat` synthesizes `0666`/`0444` (verified in `GOROOT/src/os/types_windows.go` `fileStat.mode()`: readonly attr → `0444`, else `0666`), so it would **always warn spuriously**. **Fixed at 14:03** with `runtime.GOOS == "windows"` early return (runtime check, not build tag — functionally equivalent). |

No other non-portable symbols exist in the repo (grep for `syscall.|golang.org/x/sys|Flock|LOCK_EX|EWOULDBLOCK` returned only the rows above; `golang.org/x/sys` is now a **direct** dep, `go.mod:10` `golang.org/x/sys v0.49.0`).

### 2. Atomic file replace (`atomicWrite`)

- Current: `internal/autosvc/files.go:31` `atomicWrite`, rename at **`files.go:59` → plain `os.Rename(tmp, path)`**. No `replace_*.go` files exist yet.
- **Evidence-based correction of the stated premise:** on Windows `os.Rename` does *not* use the legacy `MoveFile`. Chain verified in local GOROOT: `os/file.go:437` → `os/file_windows.go:263-267` → `internal/syscall/windows/syscall_windows.go:357-366` = **`MoveFileEx(..., MOVEFILE_REPLACE_EXISTING)`** (also confirmed by `GOROOT/src/os/root_test.go:3254` comment). So rename-over-existing **works** in the normal case. The failing `syscall.Rename`→`MoveFile` path (`GOROOT/src/syscall/syscall_windows.go:647-657`) is *not* what `os.Rename` calls.
- **Real Windows-specific failure modes that remain** (from Windows file semantics + the MoveFileEx contract): (1) destination has the read-only attribute → `ERROR_ACCESS_DENIED` (5); (2) destination held open by another process (editor/AV/indexer) without `FILE_SHARE_DELETE` → `ERROR_SHARING_VIOLATION` (32); (3) transient AV/indexer locks. On Unix, rename over an open file always succeeds — these are Windows-only. Constants verified present in `golang.org/x/sys@v0.48.0/windows/zerrors_windows.go:158,185`.
- **Portable fix (proposed, not yet in repo):** build-tagged `replaceFile` (layout in §b).

### 3. File locking

Landed at 14:03:54 and verified compiling for all 5 targets:
- `internal/autosvc/lock_unix.go` (`//go:build !windows`): unchanged `syscall.Flock(LOCK_EX|LOCK_NB)` logic; `ErrLockBusy` returned on `EWOULDBLOCK/EAGAIN`.
- `internal/autosvc/lock_windows.go` (`//go:build windows`): `windows.LockFileEx(handle, LOCKFILE_EXCLUSIVE_LOCK|LOCKFILE_FAIL_IMMEDIATELY, 0,1,0, &overlapped)`; maps `windows.ERROR_LOCK_VIOLATION` → `ErrLockBusy`; `Unlock()` uses `windows.UnlockFileEx` then `Close`. Constants verified: `LOCKFILE_FAIL_IMMEDIATELY=0x1`, `LOCKFILE_EXCLUSIVE_LOCK=0x2` (`x/sys/windows/syscall_windows.go:66-68`), `ERROR_LOCK_VIOLATION=33` (`zerrors_windows.go:186`). API `acquireLock(path) (*fileLock, error)` / `Unlock() error` unchanged; OS releases the lock when the handle closes (crash-safe). This is preferable to an `O_EXCL` lock-file fallback (no stale-lock cleanup needed).

### 4. Permissions 0o700/0o600 on Windows

- `ensureStateDirs` (`files.go:12`), `ensureConfigDir` (`files.go:24`): unconditional `os.MkdirAll(...,0o700)` + `os.Chmod(...,0o700)`. On Windows `Chmod` only toggles the read-only attribute (succeeds, bits meaningless) — harmless; keep or gate (§b).
- `file.Chmod(perm)` in `atomicWrite` (`files.go:41` area): harmless on Windows (owner-write bit set → clears readonly).
- **Tests that will fail on a Windows test run** (verified assertions + Windows `mode()` semantics):
  - `internal/autosvc/files_test.go:23` (`Perm() != 0o600` → Windows gives `0666`), `:66` and `:87` (`0o700` dirs → Windows `0666`/`0444`).
  - `internal/autosvc/status_test.go:56`, `internal/autosvc/state_test.go:381` (`0o600`).
  - `internal/autosvc/files_test.go:132-162` `TestCheckKeyPermissions`: `wantLog:true` cases (`:138-140`) now can never log on Windows because `checkKeyPermissions` no-ops (`files.go:91`) → **fails on Windows**.
  - `internal/autosvc/config_test.go:18,119,158` (`"HOME": "/home/test"`): `loadConfig` rejects non-absolute HOME (`config.go:203-204`, `filepath.IsAbs("/home/test")` is false on Windows) → every `loadConfig` test errors out; even without that, `filepath.Join` yields backslashes so expected strings (`config_test.go:70` `"/home/test/.config/zed/settings.json"`, `:226`-era XDG assertions) mismatch.

### 5. SQLite / CGO

- **Was:** `internal/autosvc/mediafix.go:15` `_ "github.com/mattn/go-sqlite3"`; `sql.Open("sqlite3", "file:"+dbPath+"?_journal_mode=WAL&_busy_timeout=10000")` at (pre-edit) `:308, :508, :531, :610`; tests `mediafix_test.go` ×7 (`:16,88,123,148,173,200,247`).
- **CGO requirement & the silent-failure trap (verified in module cache):** `mattn/go-sqlite3@v1.14.53/sqlite3.go` is `//go:build cgo` (line 7) and holds the real driver + `init` registration (`sqlite3.go:438-440`); with `CGO_ENABLED=0` the package still *compiles* because `static_mock.go` (`//go:build !cgo`) registers a **stub** whose `Open` always returns `"Binary was compiled with 'CGO_ENABLED=0', go-sqlite3 requires cgo to work. This is a stub"`. I reproduced the consequences: `CGO_ENABLED=0 go build ./...` **succeeded on Linux** while `go list -deps` still contained `github.com/mattn/go-sqlite3` — i.e., all the cross-builds in this plan would be green yet `fixSession`/`RunMediaFix` would fail at first `Query` and **swallow every error** (`mediafix.go` `fixSession` returns `0,0`; `RunMediaFix` `continue`s) → media fix silently no-ops. Native Windows builds additionally need mingw-w64 + CGO; cross `GOOS=windows` from Linux cannot use CGO.
- **Switch feasibility (verified end-to-end):** `modernc.org/sqlite` is pure Go (its `go.mod` has zero cgo; verified `grep -c cgo` = 0), registers driver name **`"sqlite"`** (`modernc.org/sqlite@v1.64.0/sqlite.go:50` `driverName = "sqlite"`, `:56` `sql.Register`). I validated in two scratch copies (`/tmp/modcheck`, `/tmp/omega-sq`) with `CGO_ENABLED=0`:
  - Empirical run: `sql.Open("sqlite", "file:/tmp/x.db?_journal_mode=WAL&_busy_timeout=10000")` → `journal_mode=wal busy_timeout=10000`. modernc v1.64.0 explicitly supports mattn-style keys (`sqlite.go:348` `dsnPick(q, "_busy_timeout", "_timeout")`, `:369` `dsnPick(q, "_journal_mode", "_journal")`) **and** the canonical `_pragma=name(value)` form (`:474`). (A third-party post-mortem shows older modernc, e.g. v1.37.0, silently *ignored* mattn-style keys — so pin ≥1.64.0.)
  - Full swap copy: builds for windows/amd64, darwin/arm64, linux with `CGO_ENABLED=0`; `go test ./internal/autosvc/` green; `go get modernc.org/sqlite@v1.64.0 && go mod tidy` fully removes `mattn/go-sqlite3` from `go.mod`.
- **Landed in repo at ~14:05:** `mediafix.go:16` `_ "modernc.org/sqlite"`, new helper `mediafix.go:23-25` `func sqliteDSN(path string, busyTimeoutMs int) string` returning `"...?_pragma=busy_timeout(N)&_pragma=journal_mode(WAL)"`, opens at `:318, :518, :541, :620` use `sql.Open("sqlite", sqliteDSN(...))`; 7 test sites also `"sqlite"`; `go.mod:12` `modernc.org/sqlite v1.64.0`. **No SQL statement needed adjustment** — only driver name and DSN (both done); all queries are plain SQL (`SELECT/UPDATE/DELETE/CREATE`-free).

### 6. Platform config paths (current defaults, `internal/autosvc/config.go`)

| Setting | Code | Current default | Correct cross-platform value |
|---|---|---|---|
| Crush config dir | `config.go:209-213` | `OMEGA_CONFIG_DIR` → `XDG_CONFIG_HOME` → `~/.config` + `crush` | Linux: unchanged (XDG). macOS: `~/.config/crush` is correct for Crush (XDG-on-mac convention). **Windows: unverified** — I could not verify where Crush reads config on Windows; keep the current fallback (it works as a location) and rely on `OMEGA_CONFIG_DIR` override; do not invent an APPDATA path without evidence. |
| State dir | `config.go:218-222` | `OMEGA_STATE_DIR` → `XDG_STATE_HOME` → `~/.local/state/omega-auto-services` | Same reasoning; `~/.local/state` on Windows is unusual but harmless as a default since it is under HOME; env override exists. Optionally `%LOCALAPPDATA%\omega-auto-services` — *recommendation only, unverified against any consumer*. |
| pi agent dir | `config.go:304` | `~/.pi/agent` (override `OMEGA_DEEPAI_AGENT_DIR`) | **Unverified on Windows**; pi is expected to use the same dot-dir under HOME. Keep + override. |
| Goose | `config.go:284` | `~/.config/goose/custom_providers` (override `OMEGA_GOOSE_CONFIG_DIR`) | Same; keep + override. |
| Zed settings | `config.go:323` → `defaultZedSettingsPath(home, getenv)` | **Now platform-resolved** | Verified against Zed's own source: `zed-industries/zed/crates/paths/src/paths.rs` — `config_dir()`: macOS `~/.config/zed`, Linux `$XDG_CONFIG_HOME/zed`, **Windows `%APPDATA%\Zed`** (RoamingAppData); `settings_file() = config_dir()/settings.json`; docs `docs/src/configuring-zed.md`: macOS `~/.config/zed/settings.json`, Windows `%APPDATA%\Zed\settings.json`. **macOS `~/.config/zed` confirmed.** Landed as `zedpath_unix.go` (`//go:build !windows` → `home/.config/zed/settings.json`) and `zedpath_windows.go` (`//go:build windows` → `APPDATA/Zed/settings.json`, HOME fallback). Signature: `func defaultZedSettingsPath(home string, getenv func(string) string) string`. |

### 7. Scheduling

- **Verified facts:** no systemd/launchd/Task Scheduler artifacts exist anywhere in the repo (grep over `*` found only `AGENTS.md:74`, which references an *external* systemd user unit with `MemoryMax=512M` etc., and `AGENTS.md:80` "run `omega-auto-services once` on a timer"). The `run` mode (`internal/autosvc/cli.go:251` `runCommand`) is **already a portable in-process scheduler**: tickers for model-list refresh, full cycle, and media-fix, with signal shutdown, guarded by the cross-platform lock file (`cli.go:260` `acquireLock`).
- **Recommendation:** the in-process `run` loop *is* the portable scheduler — no new scheduler mode is needed. What's missing is only per-OS **autostart/packaging**:
  - **Linux:** keep the systemd user unit (docs only; optionally a `write-systemd` subcommand emitting `~/.config/systemd/user/omega-auto-services.service` with `ExecStart=<bin> run`, `Restart=on-failure`, and the memory caps from `AGENTS.md:74`).
  - **macOS:** `~/Library/LaunchAgents/com.omega.auto-services.plist` with `ProgramArguments=[bin, run]`, `KeepAlive=true` (or `StartInterval` if using `once`), loaded via `launchctl bootstrap gui/$(id -u)`.
  - **Windows:** Task Scheduler is sufficient and needs no code: `schtasks /create /tn OmegaAutoServices /tr "\"C:\path\omega-auto-services.exe\" run" /sc onlogon /rl limited` (or `/sc minute /mo 10` running `once`). A Windows *service* would need WinSW/NSSM or `golang.org/x/sys/svc` — not justified given `run` already loops in-process; recommend documenting `schtasks` and, if desired, an `install-hint` subcommand that prints the platform-appropriate command.
- Note: on Windows, "stop the daemon" = Ctrl+C/`taskkill` (SIGTERM never delivered — see §a); `LockFileEx` releases on handle close so a killed process cannot wedge the next run.

### 8. CI / cross-compile

- **Verified current state:** `Makefile` has no `GOOS`/cross target (`grep -c 'cross\|GOOS' Makefile` → 0); no `.github/workflows/*` anywhere in the project tree.
- **CGO constraint:** with `mattn/go-sqlite3` (now removed) CGO was required for a *working* binary on every OS; with `modernc.org/sqlite` (landed) **no CGO is needed anywhere** — `CGO_ENABLED=0` builds are now *runnable*, which I verified for all 5 target/arch combos. Keep `CGO_ENABLED=0` in cross targets to guarantee that property never regresses. `go test -race` still needs cgo → run race only on the native Linux/macOS job.

---

## (b) Exact new/changed files (with build tags and signatures)

**Already landed (verified in repo at 14:11 — no action needed):**

1. `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/lock_unix.go` — `//go:build !windows`; `type fileLock struct{ file *os.File }`; `func acquireLock(path string) (*fileLock, error)`; `func (l *fileLock) Unlock() error` (flock `LOCK_EX|LOCK_NB`, `ErrLockBusy` on `EWOULDBLOCK/EAGAIN`).
2. `.../internal/autosvc/lock_windows.go` — `//go:build windows`; same API; `windows.LockFileEx(..., LOCKFILE_EXCLUSIVE_LOCK|LOCKFILE_FAIL_IMMEDIATELY, 0, 1, 0, &l.overlapped)`, `ERROR_LOCK_VIOLATION`→`ErrLockBusy`, `UnlockFileEx` in `Unlock()`.
3. `.../internal/autosvc/zedpath_unix.go` — `//go:build !windows`; `func defaultZedSettingsPath(home string, getenv func(string) string) string` → `filepath.Join(home, ".config", "zed", "settings.json")`.
4. `.../internal/autosvc/zedpath_windows.go` — `//go:build windows`; same signature; `%APPDATA%\Zed\settings.json`, HOME/XDG fallback when APPDATA unset (bare Task Scheduler context).
5. `.../internal/autosvc/files.go` — `syscall` import and flock code removed; `checkKeyPermissions` (`:88`) returns early when `runtime.GOOS == "windows"` (`:91`).
6. `.../internal/autosvc/mediafix.go` — `_ "modernc.org/sqlite"` (`:16`); `func sqliteDSN(path string, busyTimeoutMs int) string` (`:23-25`, `_pragma=busy_timeout(N)&_pragma=journal_mode(WAL)`); `sql.Open("sqlite", sqliteDSN(dbPath, …))` at `:318, :518, :541, :620`.
7. `.../internal/autosvc/mediafix_test.go` — 7× `sql.Open("sqlite", path)`; `go.mod` now has `golang.org/x/sys v0.49.0` and `modernc.org/sqlite v1.64.0` as direct requires; `github.com/mattn/go-sqlite3` removed.

**Remaining — proposed new files:**

8. `.../internal/autosvc/replace_unix.go` — `//go:build !windows`
   ```go
   func replaceFile(oldpath, newpath string) error { return os.Rename(oldpath, newpath) }
   ```
9. `.../internal/autosvc/replace_windows.go` — `//go:build windows`
   ```go
   // replaceFile: os.Rename already maps to MoveFileEx(MOVEFILE_REPLACE_EXISTING),
   // but that fails with ERROR_ACCESS_DENIED (read-only dest) and
   // ERROR_SHARING_VIOLATION (dest open without FILE_SHARE_DELETE).
   func replaceFile(tmp, path string) error
   ```
   Logic: up to 10 attempts of `os.Rename`; on `ERROR_ACCESS_DENIED` clear the read-only attribute (`os.Chmod(path, info.Mode().Perm()|0o200)`) and retry; on `ERROR_SHARING_VIOLATION` sleep 20 ms and retry; any other error → return immediately; final fallback `os.Remove(path)` + `os.Rename` (brief non-atomic window, last resort only). Uses `errors.Is` against `windows.ERROR_ACCESS_DENIED`/`ERROR_SHARING_VIOLATION` (present in `x/sys/windows/zerrors_windows.go:158,185`; `*os.LinkError` unwraps to `Errno`).
10. Change `.../internal/autosvc/files.go:59`: `os.Rename(tmp, path)` → `replaceFile(tmp, path)` (the only edit to `files.go`).

**Remaining — proposed test-side changes (per-file):**

11. `.../internal/autosvc/files_test.go` — gate `TestAtomicWrite` perm assert (`:23`), `TestEnsureDirs` (`:66`), `TestEnsureConfigDirTightensExistingPermissions` (`:87`), and `TestCheckKeyPermissions` (`:132-162`) for Windows (§d).
12. `.../internal/autosvc/status_test.go:56`, `.../internal/autosvc/state_test.go:381` — same gating.
13. `.../internal/autosvc/config_test.go` — OS-aware fixtures: replace `"/home/test"` literal with `filepath.Join(string(filepath.Separator)+"home"+string(filepath.Separator), "test")`-style helpers (or a `testHome()` helper) and compare with `filepath.Join(...)`; gate/parameterize the Zed assertion at `:70` and XDG assertions at `:226-231` (§d).
14. New `.../internal/autosvc/zedpath_test.go` — `func TestDefaultZedSettingsPath(t *testing.T)` with `runtime.GOOS`-based expectations (§d).
15. `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/Makefile` — add `cross` target (§e).
16. Optional: `.github/workflows/ci.yml` matrix (§e).

---

## (c) Ordered implementation steps

1. **Re-baseline before editing** (the repo is being concurrently edited): re-run `CGO_ENABLED=0 GOOS=windows go build ./...` etc. (all green at 14:11) and `go test ./internal/autosvc/` to confirm your starting point; re-grep `Flock|mattn|sqlite3` to confirm items in §b(1-7) are still present.
2. **Atomic replace:** add `replace_unix.go` + `replace_windows.go` (§b 8-9); change `files.go:59` to `replaceFile(tmp, path)` (§b 10). Windows semantics come from GOROOT (`os/file_windows.go:263` → `internal/syscall/windows/syscall_windows.go:366`); do not add a blind remove-first fallback *before* the retry loop — only as last resort.
3. **Permission-test gating:** apply §b(11-13) so the suite is green on a Windows runner; keep production `Chmod 0o700/0o600` calls as-is (harmless on Windows) — no build tags needed there since `runtime.GOOS` gating already exists in `checkKeyPermissions`.
4. **Zed path tests:** add `zedpath_test.go` (§b 14) covering: unix → `~/.config/zed/settings.json`; windows → `%APPDATA%\Zed\settings.json` when `APPDATA` set, HOME fallback when empty.
5. **Config path resolver generalization (optional, evidence-limited):** extract `defaultConfigDir(home, getenv)` / `defaultStateDir(home, getenv)` / `defaultPiAgentDir(home)` next to `defaultZedSettingsPath` using the same build-tag pattern, keeping current XDG/HOME behavior on `!windows`; **do not** invent APPDATA paths for Crush/pi/goose without verifying the consuming tools (I could not verify them). Tests: per-OS expectation tables keyed on `runtime.GOOS`.
6. **Makefile `cross` target** (§e step 1) and run it; fix any regressions.
7. **CI** (§e step 2): native test matrix (ubuntu/macos/windows) + Linux cross-build job. Race only where cgo exists.
8. **Scheduling deliverables:** add `deploy/systemd/omega-auto-services.service` (port of `AGENTS.md:74` caps), `deploy/launchd/com.omega.auto-services.plist`, and a `README` section with the `schtasks` one-liner — no binary changes; `run` mode is already the portable in-process scheduler (`cli.go:251`).
9. **Docs:** update `AGENTS.md:74` (systemd is Linux-only; point to the new deploy files) and note the Windows SIGTERM semantics.

---

## (d) Test additions

1. **`TestAtomicWrite` perm gating** (`files_test.go:12`): keep content/leftover-temp assertions on all OSes; wrap `:23` (`Perm() != 0o600`) in `if runtime.GOOS != "windows"` (Windows expects `0666` per `GOROOT/src/os/types_windows.go`). Better: assert `wantPerm(t)` helper with per-OS expected value so Windows asserts *its* semantics instead of skipping.
2. **`TestEnsureDirs` / `TestEnsureConfigDirTightensExistingPermissions`** (`files_test.go:53,72`): gate the `0o700` checks (`:66`, `:87`) the same way; the `Chmod(0o755)` setup (`:77`) succeeds on Windows (readonly toggle) — keep.
3. **`TestCheckKeyPermissions`** (`files_test.go:132`): add `if runtime.GOOS == "windows" { t.Skip(...) }` — `checkKeyPermissions` is intentionally a no-op there (`files.go:91`), so the `wantLog:true` rows would fail.
4. **`status_test.go:56` and `state_test.go:381`**: gate the `0o600` assertions (or per-OS expected mode helper shared via `helpers_test.go`).
5. **`config_test.go` OS-aware fixtures**: introduce `func testHome() string` returning `/home/test` on unix and `C:\home\test` (built with `filepath`) on Windows; assert default dirs with `filepath.Join` (`:70` zed, `:226-231` XDG). Without this, `config.go:203` (`filepath.IsAbs`) makes *every* `loadConfig` test fail on Windows.
6. **`zedpath_test.go`** (new): table test of `defaultZedSettingsPath` for both compiled variants — runs natively on each CI OS (build tags mean only the host variant is exercised per runner; cross-`vet` at least type-checks both).
7. **Lock test**: existing `TestFileLock` (`files_test.go:108`) is already portable — it will exercise `LockFileEx` on the Windows runner with **no changes**; keep as the cross-platform lock contract test.
8. **SQLite smoke test** (new, cheap): `TestSQLiteDriverPortable` — `sql.Open("sqlite", sqliteDSN(t.TempDir()+"/t.db", 100))`, create table, insert, `PRAGMA journal_mode` returns `wal` — proves the driver registration + DSN work under whatever CGO mode the test binary was built with (catches a future regression to a cgo-only driver).
9. **Atomic-replace Windows test**: extend `TestAtomicWrite` with a case that pre-creates the destination as **read-only** (`os.Chmod(path, 0o444)`), then rewrites — passes on Windows only if `replaceFile` clears the attribute; on unix rename ignores dest perms so it passes trivially (harmless cross-platform assertion).

---

## (e) Build/CI commands

**Step 1 — Makefile additions** (in `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/Makefile`):

```make
.PHONY: cross
cross:
	CGO_ENABLED=0 GOOS=linux   GOARCH=amd64 go build ./...
	CGO_ENABLED=0 GOOS=windows GOARCH=amd64 go build ./...
	CGO_ENABLED=0 GOOS=windows GOARCH=arm64 go build ./...
	CGO_ENABLED=0 GOOS=darwin  GOARCH=amd64 go build ./...
	CGO_ENABLED=0 GOOS=darwin  GOARCH=arm64 go build ./...
	CGO_ENABLED=0 GOOS=windows go vet ./...   # type-checks _test.go files too
	CGO_ENABLED=0 GOOS=darwin  go vet ./...
```

**Step 2 — CI matrix** (`.github/workflows/ci.yml`, new):

```yaml
jobs:
  test:            # native runners; runs the OS-gated tests from §d
    strategy: { matrix: { os: [ubuntu-latest, macos-latest, windows-latest] } }
    runs-on: ${{ matrix.os }}
    steps: [checkout, setup-go 1.27.x, run: go test -count=1 ./...]
  race:            # cgo exists here
    runs-on: ubuntu-latest
    steps: [checkout, setup-go, run: go test -race -count=1 ./...]
  cross:           # the regression gate for non-portable symbols
    runs-on: ubuntu-latest
    steps: [checkout, setup-go, run: make cross]
```

**Commands I actually executed as verification (all with `CGO_ENABLED=0`, all passing at 14:11:22):**

```
CGO_ENABLED=0 GOOS=linux   go build ./...          # LINUX_BUILD_OK
CGO_ENABLED=0 GOOS=windows GOARCH=amd64 go build ./...   # WIN_AMD64_OK
CGO_ENABLED=0 GOOS=windows GOARCH=arm64 go build ./...   # WIN_ARM64_OK
CGO_ENABLED=0 GOOS=darwin  GOARCH=amd64 go build ./...   # DARWIN_AMD64_OK
CGO_ENABLED=0 GOOS=darwin  GOARCH=arm64 go build ./...   # DARWIN_ARM64_OK
CGO_ENABLED=0 GOOS=windows go vet ./... && CGO_ENABLED=0 GOOS=darwin go vet ./...  # CROSS_VET_OK
go test -count=1 ./internal/autosvc/               # ok 1.6s, TEST_OK
```

**CGO notes:** no CGO is required anymore (modernc landed) — keep `CGO_ENABLED=0` in `cross` so a cgo-only dependency can never sneak back in silently (that was the exact trap with `mattn/go-sqlite3`: builds green, runtime stub). `go test -race` requires cgo → restrict to ubuntu/macos jobs. Windows *native* CI needs no gcc. The `Makefile install` target (`install -d -m 0755`) is Unix-only — leave it; document `copy bin\*.exe` for Windows.

**Known-unverified items (stated explicitly):** Crush's config-dir location on Windows, pi agent's dir on Windows, and goose's dir on Windows could not be verified from any consumer's source — the plan keeps current HOME/XDG-style defaults plus their existing env overrides rather than guessing APPDATA paths; only Zed's paths are externally verified (zed source + docs, §a.6).

## 10. candy-perf-audit

*2026-12-07 13:37 UTC - unknown model*

I've read the full probe/scheduling/mediafix/writers code in `internal/autosvc` and `internal/feed`. Findings below, ordered by estimated impact.

---

## Highest impact — mediafix (per-tick cost dominates)

**1. Whole-home-directory walk every 60s**
`/home/omega/.../omega/internal/autosvc/mediafix.go:357-404` (`findCrushDBs`) walks the entire `$HOME` tree (depth ≤6) via `filepath.Walk`, and `mediafix.go:511` refreshes the cache every 60s. Only ~15 dir names are skipped (`.git`, `node_modules`, `.cache`, `target`…) so big trees (`.local`, `Downloads`, `Projects`, `Library`) are fully traversed every minute — thousands of `lstat` syscalls/minute, and it will spin up/park disks.
Fix: discover once at startup + watch only known `.crush` dirs, or raise the TTL to ≥15 min, or keep a small mtime-heap. Impact: removes the single largest recurring IO cost of the daemon.

**2. N+1 DB round-trips per tick, serial per DB/session**
`mediafix.go:624` `listSessions` scans the whole `sessions` table (`SELECT id, title, message_count … ORDER BY created_at DESC`), then `mediafix.go:636` issues `sessionState()` (mediafix.go:466-471) — a `COUNT(*) + MAX(rowid)` — **per session per tick** even when the cached state is unchanged. Multiple DBs × dozens of sessions = hundreds of small queries/min.
Fix: fold the count into the `listSessions` join, or maintain a single `SELECT session_id, COUNT(*), MAX(rowid) GROUP BY session_id` and diff in Go. Impact: cuts DB round-trips by ~1 per session per minute.

**3. Candidate scan must read every `parts` blob; `%LIKE%` can't use indexes**
`mediafix.go:161` + `planSessionImages` (`mediafix.go:199-225`): `WHERE session_id = ? AND parts LIKE '%"data":"iVBOR%' ...` — the leading-wildcard `LIKE` forces reading and string-matching the **entire `parts` JSON (multi-hundred-KB base64) for every message of the session**. Combined with (2) it's the main mediafix CPU cost on image-heavy sessions. Verify Crush's `messages` table has an index on `session_id`; if not, every `sessionState` is a full-table scan too.

**4. Each touched message is JSON-decoded twice into `[]map[string]any`, then updated outside a transaction**
`findMediaSlots` (mediafix.go:164-194) and `applySessionPlan` (mediafix.go:263-306) each `json.Unmarshal` the same `parts` into `[]map[string]any` — the worst decoding shape (interface{} boxing per key/value per part) — then re-`Marshal`. `applySessionPlan` issues one `SELECT parts` + one `UPDATE parts` per message (mediafix.go:260, 304), each autocommitting a separate WAL commit (mediafix.go:318, DSN has `journal_mode(WAL)`).
Fix: wrap each session's apply in a single transaction, and decode `parts` into a typed struct with `json.RawMessage` passthrough — or a byte-offset scanner that blanks only the matched base64 spans without full unmarshal. Impact: 2-5x faster fix pass + far fewer allocations.

**5. Media fix is fully serialized**
`RunMediaFix` (mediafix.go:589-677) processes DBs sequentially and sessions strictly in order; nothing is parallelized. Because Crush's SQLite is file-locked per DB it can't go per-writer easily, but sessions within a DB (read-only plan phase) could be parallelized. Low-medium.

## Highest impact — probe scheduling / catalog fetch

**6. Catalog re-fetch for every provider every 30s (default) — ~20x redundant**
`config.go:234` default `OMEGA_MODEL_LIST_REFRESH_SECONDS=30`, `cli.go:346-348` calls `RunModelListRefresh` on every tick → `service.go:292-303` fetches the **full `/v1/models` catalog** (8 MiB cap, decoded into 5 maps + dedup map at `probe.go:202-268`) per provider serially, ~20x per 10-min cycle, plus again inside every full cycle. The diff writes nothing when unchanged (`service.go:345`), so all that network + decode is pure waste, and it's *serial* across providers (`service.go:282-289`), so one slow endpoint delays all.
Fix: cap refresh to ~3-5 min, or skip a refresh that happens <60s after the cycle's fetch; parallelize providers. Impact: removes the majority of non-probe network calls and their allocations.

**7. Full-rerun media burst = ~4 requests/model spawned on one cycle**
On `FullRerunInterval` (24h default, `config.go:246`) `service.go:201-209` clears all retry backoffs, `service.go:441-457` selects **every** model, and `service.go:464-475` marks nearly all chat models for media recheck (MediaCheckedAt typically >6h old), so each OK chat model fires 3 sequential media POSTs (`probe.go:610-615`). For ~150 NVIDIA chat models that's a ~600-request burst against the router queue — exactly the saturation the code comments (probe.go:584-587, service.go:459-463, plan.go:108-112) warn about.
Fix: gate the media re-probe on full-rerun (skip media behind `fullRerun`), or stagger media probes across the following cycles. Impact: avoids the single worst request-rate spike.

**8. Media probing occupies workers serially, media results throttle liveness**
`probe.go:598-615`: each worker that answers OK then runs image→audio→video sequentially (each `probeChatMedia` also competes for the global 6-slot limiter, `probe.go:515-518`), so with default `Concurrency=3` only 3 models get media-probed at a time and each takes ~4 round-trips of wall time. Cost control already exists (MediaRecheckInterval default 6h, inconclusive attempts counted — `service.go:471-482`, `plan.go:194-197`) — good — but the scheduling makes it slow. Fix: run media probes as a second wave (fallthrough to remaining slots) or a separate pool sized above the liveness pool.

## IO / allocation hot spots

**9. State files rewritten wholesale, `MarshalIndent`, double fsync per write**
`state.go:250-257` uses `json.MarshalIndent` (2-3x bigger than compact) for the full per-model state, and every write goes through `atomicWrite` (`files.go:31-69`) = temp file + `file.Sync()` + rename + **directory fsync**. Happens on every apply, every `StateDirty` cycle (`service.go:507-514`, `plan.go:173,294`), plus a full-reload + extra save on full rerun (`service.go:204-206`, 570). 
Fix: `Marshal` compact + only the cheap dir-sync batching; skip the reset-save in full rerun by folding reset into `runProvider`. Impact: daily/weekly disk churn; low frequency so minor.

**10. Key files re-read on every refresh (every 30s) and every cycle**
`service.go:293` and `service.go:398` call `loadProviderKey` → `keyfile.go:57-78` does a disk read + line parse each time, i.e. ~120 reads/hour/provider for key-file providers.
Fix: cache the resolved key on the Service (or in `Provider`). Impact: negligible cost but trivially avoided.

**11. Per-probe allocation: re-marshaled constant payload + up-to-1 MiB body read**
Each `probeChat`/`probeEmbedding`/`probeRerank` re-`json.Marshal`s an identical tiny payload (`probe.go:291-316, 319-351`), and `doProbe` `io.ReadAll`s up to 1 MiB for **every** response including non-200s (`probe.go:404`).
Fix: precompute one `[]byte` payload per endpoint; on 4xx/5xx skip the body read. Impact: per-request alloc/GC reduction across ~N×10 probes/hour.

## feed package

**12. `GetHealthyKey` takes the pool-wide write lock on every feed request**
`feed/keypool.go:78-125` uses `kp.mu.Lock()` (not RLock) because it mutates `roundRobinIndex` + heals rate-limited keys, so every `/v1/feed/key`, `/v1/feed/models` and every proxied `/v1/chat/completions` (via `proxy.go:49`, `proxy.go:76` in the failover loop) serializes all feed traffic on one mutex.
Fix: heal keys under a read lock or shard; record `LastUsedAt`/assignment under the entry lock only. Impact: removes a global contention point under concurrent agents.

**13. Chat-completions proxy buffers the whole body twice**
`server.go:587` `io.ReadAll` up to 4 MiB, then `proxy.go:59` wraps it in another `bytes.NewReader`; for image payloads this is 2x the request memory. Fix: stream from `r.Body` directly. Low-medium for media-heavy requests.

**14. Hardcoded model list reallocated per `/models` call**
`server.go:153-257` `getModelsFromRegistry` builds ~10 static `ModelInfo` structs on every call — trivial but pointless; make it a package-level static slice.

## Startup / memory notes (small)

- Deepai/Zed writers run unconditionally at daemon start (`cli.go:266-275`) and each write makes a `.bak` copy (deepai.go:176,256; zed.go:157) — extra startup latency + disk churn; reads the full existing `models.json` (up to 64 MiB bound, `deepai.go:296`).
- Startup media-fix (cli.go:330-338) with a cold `sessionScans` cache scans **every session of every DB** immediately (its most expensive run).
- Defaults worth knowing: cycle 10 min, model-list refresh 30s, healthy recheck 1h, media recheck 6h, probe slot cap 6, concurrency 3 (`config.go:230-266`). Liveness probes at steady state are already throttled by `NextRetry` (1/hour/model) — that part is sound.

## Where it's already efficient (no change needed)

- Providers run in parallel within a cycle (`service.go:172-215`); state/allowlist writes are per-provider files and refresh/cycle don't overlap (single select loop, cli.go:341-377), so no lost-update race.
- Probe slot pool + early-stop on overload (`probe.go:626-640`) already protects the router; overload cooldown + provider pause (`service.go:417-424`, `483-490`) are effective.
- Media probes only for OK chat models (`probe.go:610`) and only when media state is stale — the rate is already bounded; the burst in #7 is the gap.
- `validateRC` is in-process, no subprocess (state.go:614-652).

Top 3 to fix first: **#6 (30s catalog fetches), #1/#2/#3 (mediafix home walk + per-session queries + LIKE scan), #7 (full-rerun media burst)**.

## 11. xochitl-bug-audit

*2026-12-07 13:46 UTC - unknown model*

I've completed the audit. Note: the tree was being actively refactored during the audit (a new `internal/settings` package is replacing the env config loader), so line numbers are from the current snapshot and may drift. All findings below were re-verified against current file contents.

# Prioritized defect report

## P1

**1. Unauthenticated key-proxy endpoint — `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/feed/server.go:403`**
`/v1/chat/completions` is the only route registered without `mfs.requireAuth(...)` (lines 395–403). `handleChatCompletions` (line 579) forwards any POST to the provider with the pool's real API keys, including automatic key failover. The server binds `:port` on all interfaces (`cli.go:206` `Addr: fmt.Sprintf(":%d", ...)`), so anyone who can reach the host can burn quota / use the accounts — the auth token (required by `Validate` when feed is enabled, config.go:182) is never checked on this route. Fix: wrap with `mfs.requireAuth(mfs.handleChatCompletions)` and require a registered `agent_id`.

## P2

**2. Retry reuses an already-consumed request body — `internal/feed/proxy.go:74-116` and `internal/feed/server.go:618-658`**
Both failover loops build `req` once from `bytes.NewReader(body)` and call `client.Do(req)` again on `attempt > 0` without rewinding. `req.GetBody` is populated by `http.NewRequestWithContext` for `*bytes.Reader` but never used, so the second attempt sends an empty/truncated body (400 from the provider), and `ReportFailure` degrades/marks the next key dead. Fix: per attempt, `req = req.Clone(ctx)` plus `req.Body = io.NopCloser(bytes.NewReader(body))`, or call `req.GetBody()` and reset `Body`.

**3. Media-fixer can destroy non-media tool-result data — `internal/autosvc/mediafix.go:79-83` (slots 177-184), `isBase64Media` at 129-135**
For `tool_result` parts there is no MIMEType check: any string >500 chars whose first 4 chars are one of `iVBOR /9j/ R0lGOD UklGR AAAA` is treated as media and its `data` is blanked to `""` by `applySessionPlan` (lines 276-281). The generic `AAAA` prefix also matches MP4; any long base64-encoded non-media blob (or text tool output starting with `AAAA`) is silently erased. This runs automatically every 60s across every home-directory `crush.db` with no DB backup. Fix: validate the string actually decodes as base64 and matches an image/audio/video signature before blanking; keep a `dbPath+".bak"` copy before the first strip in a cycle.

**4. Failure backoff never escalates for individual models — `internal/autosvc/plan.go:218-221, 239-247, 256-259`**
The `ResultDead`/`ResultOverloaded`/transient branches always set `RetryCount: 1` and `NextRetry = now.Add(retryBackoff(1))` (fixed 5 min). The exponential growth in `backoffState` (lines 92-93) runs only when an entire cycle has zero successes. On a healthy provider, a persistently failing model is re-probed every 5 minutes forever, contradicting the documented doubling and the unused `maxRetries = 3` (line 9, dead constant). Fix: `ms.RetryCount = prior.RetryCount + 1` in those branches and feed it to `retryBackoff`.

**5. Transient transport errors permanently remove feed keys — `internal/feed/keypool.go:151-188` and `GetHealthyKey` 78-125**
`ReportFailure(id, 0, err)` on a network error counts toward `maxFailures`, and `KeyDead`/`KeyAuthFailed` are never auto-recovered — only `KeyRateLimited` expires (lines 87-92). A few flaky connection errors silently take an account out of rotation until the manual `/v1/feed/recover` call. Fix: don't count `statusCode == 0` transport errors toward permanent death, or expire `KeyDead` after a cooldown.

**6. Shell-rc parser silently drops keys with trailing comments — `internal/autosvc/env.go:311-316`**
`export KEY="nvapi-..." # comment` → `value` ends in the comment, so the `value[len(value)-1] != quote` check treats it as unterminated and skips the assignment entirely (no warning). Unquoted `export KEY=value # comment` keeps `value # comment`, which `normalizeAgentKey` rejects for whitespace. Both lose credentials from `~/.zshrc`/`OMEGA_KEYS_FILE` (the fallback for systemd/CI environments). Fix: strip ` #` / `\t#` comments before quote validation, as `readKeyFile` already does (keyfile.go:41-46).

**7. Media-fix threshold counts media-carrying messages, not images — `internal/autosvc/mediafix.go:648` (plan.mediaMessages++, line 219)**
`RunMediaFix` strips only when `plan.mediaMessages < cfg.Threshold` (default 2). A session with many images all inside one `tool_result` message (the typical batch-generation case the 422 guard targets) has `mediaMessages == 1` and is never fixed; `keep` (default 1) never trims the older images. Fix: compare `len(plan.images)` to the threshold, or keep both counters.

## P3

**8. Unbounded `mediaChecked` map — `service.go:116`**: per-provider model entries are never pruned when models leave the catalog (only ever added). Fix: delete keys for models removed from state in `refreshProviderModelList`/`runProvider`.

**9. `cfg.Logging.Level/Output` are dead config — `cli.go:26`**: `Main` uses `logging.NewDefaultLogger()` (stderr, info) and never applies `OMEGA_LOG_LEVEL`/`OMEGA_LOG_OUTPUT`. Fix: build the logger from `cfg.Logging`.

**10. `CleanupOldAssignments` never called — `internal/feed/keypool.go:328`**: `AgentAssignments` grows per agent ID; only explicit release deletes. Fix: invoke it on a timer.

**11. `once` exits 1 on a healthy no-op — `cli.go:287-291`**: a steady-state cycle ("no models due for probing" / all providers paused) returns `error "no provider was updated"` → exit code 1, so cron/supervisors report failure when nothing changed. Fix: exit 0 when no provider *failed*, distinguishing "no change" from error.

**12. `write-rc` / `write-deepai` / `write-zed` / `media-fix` never acquire the daemon lock — `cli.go:35-101` vs `runCommand` 266**: run concurrently with a `run` daemon, allowlist/state files are written from two processes (atomic rename prevents torn files, but last-writer-wins can regress the allowlist to stale state). Fix: acquire `cfg.LockFile` in these subcommands.

**13. `fixSession` swallows all errors — `mediafix.go:317-333`**: open/plan/apply failures return `(0,0)`; `FixSessionByID` (681-694) reports "not found". Silent failure hides sessions that were never stripped. Fix: propagate errors.

**14. `applySessionPlan` over-counts removed bytes — `mediafix.go:295`**: `removed += slot.size` even when the value didn't match / `changed` stays false. Fix: count only when blanking actually happened.

**15. `sqliteDSN` doesn't escape the path — `mediafix.go:24-26`**: a `crush.db` path containing `?`, `#` or `%` corrupts the DSN and the DB is silently skipped. Fix: `url.PathEscape(path)`.

**16. `replace_windows.go` remove-then-rename fallback has a data-loss window — `replace_windows.go:38-44`**: if `os.Remove(newpath)` succeeds and the follow-up rename fails, the destination is gone. Fix: rename oldpath to a temp name first, then move newpath into place.

**17. `discoveryCache` cache key ignores `extraRoots` — `mediafix.go:491-513`**: `RunMediaFix(cfg.DBRoots)` and `FixSessionByID(nil)` share one 60s cache; a call with different roots within the window gets the other's list. Fix: key the cache by roots.

**18. `WriteAllowlists` / `refreshProviderModelList` can re-add models the last cycle excluded — `service.go:246-249, 359-367`**: `available` includes every state key, including `StatusFail`/`ResultNotRouted` models the full cycle deliberately drops (plan.go:304-320), contradicting the "matches what a full cycle would write" comment. Fix: apply the same exclusion rule the plan uses.

**19. `maxRetries = 3` dead constant — `plan.go:9`**: never referenced outside tests (test comments only); tied to finding 4.

**20. Auth-token comparison is not constant-time — `server.go:384`**: `token == "Bearer "+mfs.authToken` leaks comparison timing over the network. Fix: `subtle.ConstantTimeCompare`.

# False positives / intentional behavior

- **ResultDead models staying in the allowlist** (plan.go:304-320): intentional — "All models are registered regardless of probe result; probe status tracks health only" (confirmed by plan_test.go:313-315). Only `ResultNotRouted`/`ResultAuth`-without-prior-OK are excluded.
- **`probeAllFull` goroutines** (probe.go:588-651): no leak/deadlock — the feeder always `defer close(jobs)` on overload or ctx cancel, workers drain `results`, and the channel is closed after `Wait`.
- **Degraded-guard arithmetic** in `computePlanTimed` (plan.go:271-298): `nonDefinitive*2 < previousAvailable` is correct as tested.
- **`atomicWrite` + symlink targets** (files.go:31-69, replace_unix.go:9-11): `os.Rename` replaces the symlink itself rather than following it — this is the safe behavior, not a TOCTOU vector.
- **Locking**: `paused`/`mediaChecked` maps and `Service.now` are properly mutex-protected; flock/LockFileEx release on process death; Windows lock/replace handling is correct apart from finding 16's fallback.
- **`readLimited` stat-then-read TOCTOU** is bounded by the `LimitReader`, so no unbounded read.
- **`checkKeyPermissions`** only warns (no false mode clamping) — fine.

Also flagged: the `settings` package (`internal/settings/{load,validate,watch}.go`) is a mid-refactor replacement for `config.go`'s env loader; its validation is solid (unknown-field rejection, URL scheme checks, clamping), but `watch.go`'s reload loop compares only ModTime+Size (same-mtime edits with identical size on some filesystems may be missed).

## 12. roberto-config-audit

*2026-12-07 13:50 UTC - unknown model*

**Audit snapshot: 2026-12-07 ~14:47 WAT, read-only.** The tree was being actively edited during the audit (`internal/autosvc/configcmd.go` 14:46, `cli.go` 14:43, `config.go` 14:39, `env.go` 14:41, `internal/settings/*` 14:36–14:41); line numbers below were captured at snapshot time and may drift. **Key finding: a shared settings.json system already exists** (`internal/settings`: defaults → file → env → validate → `Watcher` live reload, plus a `config` CLI in `autosvc/configcmd.go`), and `internal/autosvc` now loads through it — but `internal/config` (used by `cmd/api`, `cmd/worker`, `cmd/media-mcp`) is still pure-env and does **not** read settings.json.

| Setting | Current source | Default | Type | File:line | Live-reloadable? |
|---|---|---|---|---|---|
| **internal/config** (env-only; consumed by cmd/api, cmd/worker, cmd/media-mcp) | | | | | |
| SERVER_HOST / SERVER_PORT | env | 0.0.0.0 / 8080 | string/int | internal/config/config.go:87-88 | restart |
| SERVER_READ_TIMEOUT / SERVER_WRITE_TIMEOUT | env | 30s / 30s | dur | config.go:89-90 | restart |
| DB_HOST/PORT/USER/PASSWORD/NAME/SSL_MODE | env | localhost/5432/omega/""/omega_production/disable | str/int | config.go:93-98 | restart |
| DB_MAX_CONNS / DB_MAX_IDLE_CONNS | env | 25 / 5 | int32 | config.go:99-100 | restart |
| STORAGE_ENDPOINT/ACCESS_KEY/SECRET_KEY/BUCKET/REGION/USE_SSL | env | localhost:9000/""/""/omega-assets/us-east-1/false | str/bool | config.go:103-108 | restart |
| NVIDIA_API_KEY; NVIDIA_API_KEY_1..3 (pool, falls back to single) | env | "" | secret | config.go:111, 215-224 | restart |
| NVIDIA_BASE_URL / NVIDIA_TIMEOUT / NVIDIA_MAX_RETRIES | env | https://ai.api.nvidia.com / 120s / 3 | str/dur/int | config.go:113-115 | restart |
| MCP_SERVER_NAME / MCP_SERVER_VERSION / MCP_TRANSPORT | env | omega-media-mcp / 1.0.0 / stdio | str | config.go:118-120; transport∈{stdio,http} :161-165 | restart |
| JOB_WORKER_COUNT / QUEUE_SIZE / MAX_RETRIES / RETRY_DELAY / TIMEOUT / CONCURRENCY_LIMIT | env | 4 / 100 / 3 / 5s / 3600s / 10 | int/dur | config.go:123-128 | restart |
| OMEGA_ENV (production ⇒ NVIDIA_API_KEY required) | env | "" | str | config.go:167-169 | restart |
| Validation/clamping: port 1–65535, worker/queue≥1, jobTimeout>0, nvidiaTimeout>0 | — | — | — | config.go:140-179; parse-failure silently falls back :189-196,202-209,228-235 | — |
| **internal/settings** (shared settings.json; overlays env; consumed by autosvc only) | | | | | |
| OMEGA_SETTINGS_FILE (file path; else `<XDG_CONFIG_HOME>/omega/settings.json`) | env | derived | path | internal/settings/settings.go:264-277 | restart (path fixed at load) |
| OMEGA_SETTINGS_RELOAD_SECONDS (watcher poll) | env | 30s (0=off) | dur | settings/env.go:101; defaults.go:61 | live (watch.go:21-59) |
| All OMEGA_* daemon vars (see autosvc rows) | env overlay | see defaults | — | settings/env.go:64-153 | live via watcher |
| SERVER_*/DB_*/STORAGE_*/NVIDIA_*/MCP_*/JOB_* (same names as internal/config) | env overlay | same defaults as config pkg | — | settings/env.go:183-218 | live only for autosvc consumers |
| OMEGA_MODEL_FEED_* incl. AUTH_TOKEN, CORS_ORIGINS | env overlay | port 8090, 30s/30s timeouts, cooldown 5m, maxFailures 3 | — | settings/env.go:156-176 | live for autosvc |
| OMEGA_KEYS_FILE, OMEGA_MAX_ACCOUNTS, OMEGA_<FAMILY>_ENABLED | env overlay | keys file none, 99, true | — | settings/env.go:140-153 | live |
| OMEGA_MEDIA_FIX_* | env overlay | on/keep 1/threshold 2/60s/maxDB 0 | — | settings/env.go:119-137 | live |
| OMEGA_LOG_LEVEL / OMEGA_LOG_OUTPUT | env overlay | info / stderr | str | settings/env.go:179-180 | live (new loggers) |
| Defaults (all sections) | const | AutoServices 10m/30s/15m/15m/24h/60s/3/6/1h/6h/2m | — | settings/defaults.go:32-62 | — |
| | | MediaFix on/1/2/60s; Families NVIDIA+TokenHarbor (128000 max-tokens) | | defaults.go:63-97 | — |
| | | Feed 8090/30s/30s/RPS 100/burst 200/maxIPs 10000/cooldown 5m/fails 3 | | defaults.go:98-109 | — |
| | | Logging info/stderr; Server 127.0.0.1:8080/30s/30s; DB localhost:5432 require 25/5 | | defaults.go:110-125 | — |
| | | Storage localhost:9000 omega-assets us-east-1 SSL; NVIDIA ai.api.nvidia.com 120s/3; MCP stdio; Job 4/100/3/5s/1h/10 | | defaults.go:126-145 | — |
| Clamps | const | interval≥30s, refresh≥5s & ≤interval, probe/provider≥30s, models≥5s, rerun/recheck≥60s, concurrency 1–64, maxAccounts 1–999, feed timeouts≥5s, cooldown≥10s | — | settings/load.go:96-161 | — |
| Validation (collects all errors) | — | secure https-or-localhost URLs, ports 1–65535, log level, ssl_mode, transport, feed.auth_token required | — | settings/validate.go:11-124; unknown JSON keys rejected load.go:33 | — |
| **internal/autosvc** (config fields all settings-backed; `Config` = config-like, see below) | | | | | |
| HOME (must be absolute), XDG_CONFIG_HOME/XDG_STATE_HOME | env | ~/.config, ~/.local/state | path | autosvc/config.go:203-213; settings/defaults.go:21-30 | restart |
| OMEGA_KEYS_FILE; `<FAMILY>_AGENT_<N>` creds (env→settings.accounts→keys file) | env | none | secret | autosvc/env.go:31, 239, 252; config.go:226-238 | live (re-resolved on reload) |
| maxRetries (per-model fail→StatusFail) | const | 3 | int | autosvc/plan.go:9 | startup |
| failureBackoffBase / failureBackoffMax | const | 5m / 60m (exponential) | dur | plan.go:12,14 | startup |
| defaultHealthyRecheck fallback | const | 1h | dur | plan.go:17 | superseded by settings healthy_recheck_interval |
| maxAgentAccountsDefault (settings can override up to 999) | const | 99 | int | autosvc/env.go:28,57-59 | live |
| HTTP transport: dial 30s, keepalive 30s, idle 90s, TLS 15s, Expect 1s, idle conns = concurrency×4/×2 | const | — | dur/int | autosvc/probe.go:65-74 | startup |
| probeSlotLimit fallback when configured<1 | const | 6 | int | autosvc/service.go:64-70 | live (cfg) |
| Primary/small model max-tokens overrides | const | 32768 / 16384 | int | autosvc/state.go:533,535 | startup |
| Model-feed CORS read directly from env (defaults localhost:3000,8080), methods/headers/maxAge 60 | env+const | localhost:3000,8080 | — | autosvc/cli.go:193-200 | restart (runFeed) |
| Feed middleware: request timeout 30s; rate limit 100 rps/200 burst/5min sweep; ReadHeader 10s; Idle 120s; MaxHeader 1MiB; shutdown 15s | const | — | — | cli.go:190,208,216-218,240 | restart (feed mode) |
| Live reload wiring (resets tickers, rebuilds Service, rewrites client configs) | — | interval=30s | — | cli.go:321-340, 356-377; watch.go | yes |
| Config-like struct fields: Interval, ModelListRefreshInterval, ProbeTimeout, ProviderTimeout, FullRerunInterval, ModelsTimeout, Concurrency, MaxProbeConcurrency, HealthyRecheckInterval, MediaRecheckInterval, OverloadCooldown, ProbingEnabled, dirs, Goose/Deepai/Zed, ReloadInterval, SettingsPath, ModelFeed{Enabled,Port,BaseURL,AuthToken,Read/WriteTimeout}, KeyPool{Cooldown,MaxFailures}, Logging{Level,Output}, MediaFix{Enabled,Keep,Threshold,Interval,DBRoots,MaxDBBytes} | settings | — | — | autosvc/config.go:58-101,249-300 | live |
| Runtime state (NOT settings): ProviderDir, LockFile, StatusFile (derived :301-303); Provider warnings; per-model RetryCount/NextRetry; paused providers | — | — | — | config.go:301-303; service.go:71-96 | n/a |
| `config` CLI (path/show/init/get/set/unset/validate/reset-defaults) | — | — | — | autosvc/configcmd.go:11-30 | n/a |
| **internal/feed** | | | | | |
| KeyPool cooldown / max failures (overridable via Set*) | const→settings | 5m / 3 | dur/int | feed/keypool.go:57-58; cli.go:144-145 | feed restart |
| Proxy client: timeout 120s, MaxIdle 100, per-host 50, idle 90s | const | — | — | feed/proxy.go:28 | restart |
| 429 cooldown fallback | const | 10s | dur | proxy.go:100; server.go:648 | restart |
| Body caps: register 64KiB, chat 4MiB | const | — | — | feed/server.go:460,586 | restart |
| Shutdown grace | const | 10s | dur | feed/server.go:685 | restart |
| Config-like: ModelFeedServer{port,baseURL,authToken}; KeyPool{cooldown,maxFailures}; ReverseProxy{baseURL} | params | — | — | server.go:19-53 | restart |
| Runtime state: agents map, roundRobinIndex, KeyEntry counters/RateLimitUntil | — | — | — | server.go:22-36; keypool.go:21-41 | n/a |
| **internal/jobs** | | | | | |
| Queue capacity (JOB_QUEUE_SIZE **not wired**) | const | 100 | int | jobs/job.go:80,390 | restart |
| Job MaxRetries per submit (JOB_MAX_RETRIES **not wired**) | const | 3 | int | job.go:109,423 | restart |
| Worker count | config | 4 (JOB_WORKER_COUNT) | int | config.go:123; cmd/api:68, worker:61, media-mcp:89 | restart |
| JOB_RETRY_DELAY / JOB_TIMEOUT / JOB_CONCURRENCY_LIMIT | env (parsed+validated, **unused by jobs**) | 5s / 1h / 10 | — | config.go:126-128 | n/a |
| **internal/database** | | | | | |
| Config{Host,Port,User,Password,DBName,SSLMode,MaxConns,MaxIdleConns,ConnMaxLifetime,ConnMaxIdleTime} | config | lifetime 1h, idle 30m (mains never set them) | — | pool.go:26-37,56-64 | restart |
| **internal/storage** | | | | | |
| Config{Endpoint,AccessKey,SecretKey,Bucket,Region,UseSSL} | config | see STORAGE_* | — | storage/storage.go:44-51; config.go:103-108 | restart |
| Presigned URL expiry | param (caller) | none | dur | storage.go:104 | n/a |
| **internal/quality** | — none — | | | quality/controller.go:57-105 (rules hardcoded stubs) | n/a |
| **internal/production** | | | | | |
| ffmpegPath | const | "ffmpeg" | str | production/assembly.go:37 | restart |
| Frame rate assumption 30fps; preset fast; codecs libx264/pcm_s16le/aac | const | — | — | assembly.go:47,56,79,124 | restart |
| Asset base dir | const | storage/assets | path | assembly.go:193 | restart |
| **internal/continuity** | — none — (DB-backed, no tunables) | | | continuity/manager.go | n/a |
| **internal/mcp** | | | | | |
| maxPromptLength / maxDimension / maxDurationSecs | const | 100000 / 8192 / 300 | int | mcp/tools.go:14-16 | restart |
| Feed-client HTTP timeout | const | 30s | dur | mcp/feedclient/model_feed_client.go:27 | restart |
| MCP name/version/transport | config | see MCP_* | — | config.go:118-120 | restart |
| **internal/middleware** | | | | | |
| OMEGA_TRUSTED_PROXIES (comma CIDRs; else 127.0.0.0/8, ::1/128) | env | loopback | CIDRs | middleware/middleware.go:77-94 | restart (package var init) |
| RateLimiter client cap | const | 10000 | int | middleware.go:245 | restart |
| Stale token-bucket eviction | const | 10m | dur | middleware.go:312 | restart |
| RateLimiter(rate,burst,sweep) / TimeoutMiddleware(timeout) | params | callers use 100/200/5m and 30s | — | cli.go:190,208; cmd/api:107,110 | restart |
| CORSMiddleware{origins,methods,headers,expose,credentials,maxAge} | params | maxAge 60 (feed) | — | middleware.go:133-158; cli.go:195-201 | restart |
| **internal/circuit** | | | | | |
| DefaultConfig: MaxFailures, ResetTimeout, MaxRequests, FailureThreshold, MinRequests | const | 5, 30s, 3, 0.5, 10 | — | circuit/breaker.go:174-181 | new breakers only (registry is global) |
| Runtime state: state, failures, successes, totalRequests | — | — | — | breaker.go:31-40 | n/a |
| **internal/auth** | — none — (MemoryStore, no TTL) | | | auth/auth.go:31-56 | n/a |
| **internal/logging** | | | | | |
| Default logger level/output, AddSource | const | info / stderr / true | — | logging/logger.go:31,38-40 | restart (per-logger) |
| **internal/metrics** | | | | | |
| Per-path duration sample window | const | 1000 samples | int | metrics/metrics.go:46-47 | restart |
| **internal/health** | — none — | | | health/health.go:15-19 (status enums) | n/a |
| **cmd/api** | | | | | |
| OMEGA_API_KEYS (comma list, scopes read/write) | env | "" | secret | cmd/api/main.go:85-89 | restart |
| Rate limit / handler timeout / ReadHeader / Idle / shutdown | const | 100·200·5m / 30s / 10s / 120s / 15s | — | cmd/api:107,110,118-119,129 | restart |
| Model registry path | const | configs/models.yaml | path | cmd/api:61 | restart |
| **cmd/worker** | registry path const configs/models.yaml | — | — | cmd/worker:54 | restart |
| **cmd/media-mcp** | | | | | |
| OMEGA_API_KEYS (single bearer, whole string) | env | "" (open if unset) | secret | cmd/media-mcp:211-218 | restart |
| OMEGA_CORS_ORIGINS (Origin allowlist) | env | localhost:3000,localhost:8080 | str | cmd/media-mcp:232-234 | restart |
| Bind 127.0.0.1:SERVER_PORT; ReadHeader 10s; Idle 120s; shutdown 15s | const | — | — | media-mcp:122,129-130,138 | restart |
| **cmd/auto-services** | delegates to autosvc.Main (no settings of its own) | — | — | cmd/auto-services/main.go:11 | n/a |
| **cmd/verify-endpoints** (flags, not env except key) | | | | | |
| -config / -report / -key-env / -mode | flag | configs/models.yaml / docs/research/endpoint-probe-results.md / NVIDIA_API_KEY / schema | str | verify-endpoints:65-68,173 | restart (CLI) |
| -concurrency / -timeout / -poll-timeout / -cost-threshold | flag | 4 / 30s / 900s / $0.50 | — | verify-endpoints:42-44,71-74 | restart (CLI) |
| Auth-preflight client; async poll backoff 2s→30s | const | — | — | verify-endpoints:324,511-512 | restart (CLI) |
| **Gaps** | | | | | |
| `settings.Feed.CORSOrigins` written by env (settings/env.go:164-171) but `runFeed` reads raw env instead (cli.go:193) | gap | — | — | — | fix wiring |
| `Feed.RateLimitRPS/Burst/MaxIPs` defaults exist (defaults.go:102-104) but callers hardcode 100/200/10000 | gap | — | — | cli.go:208; middleware.go:245 | fix wiring |
| `cmd/*` ignore settings.json entirely (internal/config is env-only) | gap | — | — | internal/config/config.go:84-136 | fix wiring |
| `database.Config.ConnMaxLifetime/IdleTime` have no env (always 1h/30m defaults) | gap | 1h/30m | — | pool.go:56-64 | add env |
| autosvc `Config.ProviderDir/LockFile/StatusFile`, `ReloadInterval`, `SettingsPath` = derived/runtime, not user settings | note | — | — | config.go:301-303,88-92 | n/a |

**Proposed settings.json sections** (the file `internal/settings` already serializes — `config init` writes exactly this; sections per package):

```json
{ "autoservices": { "probing_enabled": true, "base_url": "https://integrate.api.nvidia.com/v1",
  "interval": "10m", "model_list_refresh_interval": "30s", "probe_timeout": "15m", "provider_timeout": "15m",
  "full_rerun_interval": "24h", "models_timeout": "1m", "concurrency": 3, "max_probe_concurrency": 6,
  "healthy_recheck_interval": "1h", "media_recheck_interval": "6h", "overload_cooldown": "2m",
  "config_dir": "~/.config/crush", "state_dir": "~/.local/state/omega-auto-services",
  "goose": {"config_dir": "...", "provider_name": "nvidia_nim"},
  "deepai": {"enabled": true, "path": "~/.pi/agent", "base_url": "..."},
  "zed": {"enabled": true, "path": "~/.config/zed/settings.json"}, "reload_interval": "30s" },
 "media_fix": {"enabled": true, "keep": 1, "threshold": 2, "interval": "60s", "max_db_bytes": 0, "db_roots": []},
 "providers": {"keys_file": "", "max_accounts": 99, "accounts": {}, "families": [NVIDIA, TOKENHARBOR]},
 "feed": {"enabled": false, "port": 8090, "base_url": "", "auth_token": "", "read_timeout": "30s",
  "write_timeout": "30s", "cors_origins": [], "rate_limit_rps": 100, "rate_limit_burst": 200,
  "rate_limit_max_ips": 10000, "key_pool": {"cooldown": "5m", "max_failures": 3}},
 "logging": {"level": "info", "output": "stderr"},
 "server": {"host": "127.0.0.1", "port": 8080, "read_timeout": "30s", "write_timeout": "30s"},
 "database": {"host": "localhost", "port": 5432, "user": "omega", "password": "", "name": "omega_production",
  "ssl_mode": "require", "max_conns": 25, "max_idle_conns": 5, "conn_max_lifetime": "1h", "conn_max_idle_time": "30m"},
 "storage": {"endpoint": "localhost:9000", "access_key": "", "secret_key": "", "bucket": "omega-assets",
  "region": "us-east-1", "use_ssl": true},
 "nvidia": {"api_key": "", "base_url": "https://ai.api.nvidia.com", "timeout": "120s", "max_retries": 3},
 "mcp": {"name": "omega-media-mcp", "version": "1.0.0", "transport": "stdio"},
 "job": {"worker_count": 4, "queue_size": 100, "max_retries": 3, "retry_delay": "5s", "timeout": "1h",
  "concurrency_limit": 10}}
```

Not covered by any section (hardcoded, would need new keys if exposed): circuit defaults (breaker.go:174-181), mcp input limits (tools.go:14-16), middleware caps (middleware.go:245,312), probe transport timeouts (probe.go:65-74), feed body caps (server.go:460,586), max-tokens overrides (state.go:533,535), ffmpeg params (assembly.go:47,56), verify-endpoints flags, and DB conn lifetimes (pool.go:56-64).

## 13. Cross-build and install binary

*2026-12-07 13:56 UTC - unknown model*

Command: cd /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega && make crossbuild 2>&1 | tail -4 && install -m 0755 bin/auto-services /home/omega/.local/bin/omega-auto-services && echo installed && go build -o /tmp/oa ./cmd/auto-services && echo built
Completed after 1m7s

cross build windows/amd64 ok
cross build windows/arm64 ok
GOOS=windows CGO_ENABLED=0 go vet ./...
GOOS=darwin CGO_ENABLED=0 go vet ./...
installed
built

## 14. Final build, crossbuild, install, lint settings

*2026-12-07 14:05 UTC - unknown model*

Command: cd /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega && make all 2>&1 | grep -cE "^ok" && make crossbuild 2>&1 | tail -3 && install -m 0755 bin/auto-services /home/omega/.local/bin/omega-auto-services && echo installed && timeout 300 golangci-lint run ./internal/settings/... 2>&1 | tail -8
Completed after 1m21s

10
cross build windows/arm64 ok
GOOS=windows CGO_ENABLED=0 go vet ./...
GOOS=darwin CGO_ENABLED=0 go vet ./...
installed
		tmp.Close()
		         ^
internal/settings/validate.go:60:7: QF1001: could apply De Morgan's law (staticcheck)
			if !(r == '_' || r >= 'A' && r <= 'Z' || r >= '0' && r <= '9') {
			   ^
5 issues:
* errcheck: 4
* staticcheck: 1

## 15. boris-research-codex

*2026-12-07 14:50 UTC - unknown model*

Failed to generate response: retry error: too many requests: Your free allowance for ':free' models is used up. It comes back on 14 Dec 2026 at 09:07 UTC. Your account is not limited: remove ':free' from the model name (use 'deepseek-v4-flash') to run this request on your plan or balance.

## 16. javier-research-hermes

*2026-12-07 14:52 UTC - unknown model*

Failed to generate response: retry error: too many requests: Your free allowance for ':free' models is used up. It comes back on 14 Dec 2026 at 09:42 UTC. Your account is not limited: remove ':free' from the model name (use 'deepseek-v4-flash') to run this request on your plan or balance.

## 17. geraldo-research-antigravity

*2026-12-07 15:02 UTC - unknown model*

## Google Antigravity — researched facts (all paths verified against official docs unless marked)

**Sources (official):** `https://antigravity.google/docs/getting-started/`, `/docs/settings/`, `/docs/mcp/`, `/docs/models/`, `/docs/install/`, `/docs/cli/reference/`, `/docs/cli/commands/effort/`, `/docs/cli/commands/context/`, `/docs/learn/context-and-tokens/`, `/docs/hooks/`, `/docs/changelog/`, `/docs/faq/`, `/docs/sdk/local-models/`. Community sources named inline.

### 1) What it is / how it runs / config locations
- Four surfaces (official): **Antigravity App** (desktop, macOS `.dmg` / Windows `.exe` / Linux tarball+packages, glibc≥2.28), **Antigravity CLI** (`agy`), **Antigravity IDE** (standalone editor from `antigravity.google/download`), plus **IDE extensions** (VS Code, JetBrains, VS 2026, Zed, Xcode, Eclipse, Android Studio) and an SDK (`pip install google-antigravity`).
- **Electron:** official changelog fix: "some websites blocked the built-in browser because its user agent exposed an **Electron token**" → App is Electron-based (official). Community-reported (not in docs): "Antigravity **Electron shell** and orphaned agy-node sidecars" (akitaonrails/ai-usagebar#635); **Antigravity IDE = VS Code OSS 1.107.0 fork** (ollama/ollama-vscode#105, community). Docs never state the IDE's codebase.
- **Config roots are `~/.gemini/...` on every platform** (docs use `~`; on Windows that is `%USERPROFILE%\.gemini\...`). I found **no** official `~/.antigravity`, `~/.config/Antigravity`, `%APPDATA%\Antigravity`, or VS Code-style `User/settings.json` for Antigravity itself (unverified/community guesses exist, see §6).
- Official paths:
  - CLI settings: `~/.gemini/antigravity-cli/settings.json` (0600, sparse writes, `$schema": "https://antigravity.google/schemas/v1/settings.json"`); keybindings: `~/.gemini/antigravity-cli/keybindings.json`.
  - Shared/global config: `~/.gemini/config/` → `config.json` (e.g. `{"userSettings":{"enableAdc":true}}`), `mcp_config.json`, `hooks.json`, `plugins/<plugin>/`, `skills/`, `rules/`, `projects/`; project overrides in `<project>/.gemini/config.json` (changelog; older `.agents/settings.json` no longer read).
  - Workspace-scoped: `<workspace>/.agents/{mcp_config.json,hooks.json,plugins/,agents/}`.
  - App data dirs (official `/docs/hooks/`): **App `~/.gemini/antigravity`**, **IDE `~/.gemini/antigravity-ide`** ("contains artifacts, knowledge items, and configuration files"), **CLI `~/.gemini/antigravity-cli`**. (A `/docs/mcp/` note also cites `~/.gemini/antigravity/mcp/` "App and IDE" — both appear in official docs.)
  - Linux BYOK secret: `~/.config/antigravity/byok-secrets.json` (0600); macOS/Windows: OS keychain/credential manager, service `antigravity.byok` (official `/docs/models/`).

### 2) Custom model providers / OpenAI-compatible endpoints
- **No arbitrary OpenAI-compatible provider in App/IDE/CLI chat.** Official statements:
  - Desktop App BYOK: "No custom endpoint URL in the App… requests directly to the public Gemini Developer API. Custom Gemini-compatible base URLs (`GOOGLE_GEMINI_BASE_URL`) are supported in **Antigravity CLI only**"; with BYOK active only Gemini models work locally; "Third-party partner models (such as **Claude and OpenAI models**) are unavailable in local conversations" — partner models come from Google's plan catalog (catalog shows Gemini 4 Neon/Carbon/Hydrogen/Argon, Gemini 3.x, **Claude Opus 5.5 / Sonnet 5.5**), not user-configured endpoints.
  - **CLI Gemini-compatible gateway (official, settings.json):**
    ```json
    { "modelProvider": "gemini", "customModelsConfig": { "customModels": [
      { "modelName": "gemini-api://https://your-endpoint.example.com/models/your-model", "label": "My model" } ] } }
    ```
    plus `export GEMINI_API_KEY=...` and `export GOOGLE_GEMINI_BASE_URL="https://your-endpoint.example.com"`. `modelProvider` accepts only `"gemini"`; `customModelsConfig` is read only when `modelProvider=="gemini"` and `GEMINI_API_KEY` is set (ignored when signed in). Entries require the `gemini-api://<base_url>/models/<model>` form — i.e. **Gemini wire format only, no OpenAI `/chat/completions`**.
  - **Enterprise model gateway (official changelog):** `admin_settings.json` + `AGY_LLM_GATEWAY_*` env overrides, model catalog `models.list[]`/`models.listSource`/live `/v1beta/models` discovery, `AGY_LLM_GATEWAY_MODELS` allowlist, `AGY_LLM_GATEWAY_PROXY_URL`, `caCertPath`, https-only for remote gateways, per-model `maxOutputTokens`, `supportsThoughtCirculation`.
  - **SDK only:** `LocalOpenAIAgentConfig(model="gemma4:26b", base_url="http://localhost:11434/v1")` — official OpenAI-compatible support for **local** Ollama/LM Studio/vLLM (not exposed in IDE/CLI).
  - **ToS (official FAQ):** may not "repurpose the Antigravity harness as a raw model proxy for an external agent loop or inference backend"; headless `agy -p` from another harness is allowed unmodified.

### 3) MCP configuration (official `/docs/mcp/`)
- Files (same schema for App, IDE, CLI): global `~/.gemini/config/mcp_config.json`; workspace `<workspace>/.agents/mcp_config.json`; plugins `<plugin-root>/mcp_config.json`. IDE: MCP Store → "View raw config" opens the same file.
- Schema — root key `mcpServers`, one transport per server (`command` stdio **or** `serverUrl`/`url` Streamable HTTP; `httpUrl`/`sseUrl` unsupported):
```json
{ "mcpServers": { "sqlite-explorer": { "command": "node",
    "args": ["/usr/local/bin/sqlite-mcp-server.js"], "env": {"SQLITE_DB_PATH": "/var/data/app.db"},
    "cwd": "...", "disabled": false,
    "enabledTools": ["toolA"], "disabledTools": [], "timeoutSeconds": 600 },
  "my-remote-server": { "serverUrl": "https://api.example.com/mcp/",
    "headers": {"Authorization": "Bearer TOKEN"}, "authProviderType": "google_credentials",
    "oauth": {"clientId": "...", "clientSecret": "..."},
    "tools": {"toolA": {"eager": true, "background": "always"}} } } }
```
  Defaults: `timeoutSeconds` 180/tool-call, 300/connect. CLI management: `agy mcp add|remove|list|enable|disable` (flags `-t stdio|http`, `-e KEY=value`, `-H "Key: Value"`, `--`), or in-session `/mcp`.
- OAuth tokens: `~/.gemini/antigravity/mcp_oauth_tokens.json`; tool schemas cached at `<app-data-dir>/mcp/<server>/<tool>.json`.

### 4) Environment variables (official unless marked)
- `GEMINI_API_KEY` — **only** read for CLI model auth, and only with `"modelProvider": "gemini"` in settings.json; `GOOGLE_API_KEY` **has no effect**; `.env` files are **not** loaded (official install doc).
- `GOOGLE_GEMINI_BASE_URL` — CLI-only Gemini-compatible endpoint override.
- `AGY_ADC_AUTH=true` + `GOOGLE_CLOUD_QUOTA_PROJECT`, `GOOGLE_CLOUD_LOCATION` (ADC); SDK: `GOOGLE_GENAI_USE_VERTEXAI=True`.
- `HTTP_PROXY` / `HTTPS_PROXY` / `NO_PROXY` — officially detected/inherited by the background server (changelog); sandboxed terminal traffic uses `sandboxProxy` settings object (`http.address`, `certFile`, `username`/`password`), not these.
- Enterprise gateway: `AGY_LLM_GATEWAY_MODELS`, `AGY_LLM_GATEWAY_PROXY_URL`, generic `AGY_LLM_GATEWAY_*` (official changelog). **Community-reported** (undocumented): `AGY_LLM_GATEWAY_URL`, `AGY_LLM_GATEWAY_API_KEY`, `AGY_LLM_GATEWAY_HEADERS`, `AGY_LLM_GATEWAY_WIRE_PROTOCOL` (r1n7aro/Locus probe), `ANTIGRAVITY_GEMINI_DIR`, `ANTIGRAVITY_APP_DATA_DIR`, `ANTIGRAVITY_HOME`, `ANTIGRAVITY_CONFIG_DIR`, `AGY_ACCOUNT` (community repos).
- Misc official: `AGY_CLI_AUTO_COMPACT_OVERRIDE` (see §5), `AGY_CLI_DISABLE_AUTO_UPDATE`, `AGY_ALLOWED_DOMAINS`, `AGY_CLI_HIDE_LOGO`, `AGY_ERROR`, `ANTIGRAVITY_ALLOW_CPU` (SDK).

### 5) Reasoning/thinking levels and context window
- Model selector thinking levels: **Low, Medium (default), High, Extra**; "Extra" = `xhigh` (e.g. `--model gemini-4-neon-xhigh`); Orchestrator has fixed planner/executor levels (Settings → Models → Orchestrator Settings on AI Pro/Ultra).
- CLI `/effort` levels: **low, medium, high, xhigh, max** (model-dependent; Orchestrator not adjustable); persists as default across sessions; headless `agy -p "/effort"` / per-run `--effort low` (also `agy --effort low`). No dedicated `effort` key appears in the official settings.json key table (default is persisted internally; model is saved via `model` key as a label like `"... (Low)"`).
- Context window is **not user-resizable**: fixed per model; `/context` shows usage vs. limit + category breakdown; auto-compaction near the limit; `/compact` on demand; `AGY_CLI_AUTO_COMPACT_OVERRIDE` sets the auto-compact threshold (tokens, `800K`/`0.5M`, or `80%` up to the model window). Other official knobs: MCP tools lazy-loaded, always-on rules capped at a **20,000-token budget**, admin `models.list[]` reports per-model context-window sizes, SDK `.lightweight()` sets a 65,536-token compaction threshold.

### 6) CLI/binary names, versions
- Binary: **`agy`** (default `~/.local/bin/agy` on macOS/Linux; `C:\Users\<u>\AppData\Local\agy\bin` on Windows). Installers: `curl -fsSL https://antigravity.google/cli/install.sh | bash`, `irm .../install.ps1 | iex`, `install.cmd`. Verify with **`agy --version`**; update with **`agy update`** (also `agy usage`, `agy mcp …`, `agy acp`, headless `agy -p`). Legacy `agy`/`antigravity` shell aliases are purged by the installer (official install flags) — community reports the release archive's internal program is named `antigravity` (atlanai/ai-registry, community).
- Versions cited in docs: CLI v1.5.x (e.g. v1.5.22), App/IDE v2.30–v2.38+, extension versions e.g. Zed/JetBrains v1.5.0; issue tracker: github.com/google-antigravity/antigravity-cli.

**Unverified / community-only:** VS Code-fork claim for Antigravity IDE; `~/.antigravity/extensions` (ProxyPilot code); `%USERPROFILE%\.gemini\antigravity\mcp_config.json` (unoplatform/uno spec — **conflicts with official `~/.gemini/config/mcp_config.json`, likely stale**); env vars `ANTIGRAVITY_GEMINI_DIR`/`AGY_LLM_GATEWAY_URL` etc.; no official Windows `%APPDATA%` or VS Code-style `User/settings.json` location for Antigravity config was found in official docs.

## 18. Verify Crush auth works after stale-provider cleanup

*2026-12-07 15:33 UTC - unknown model*

Command: cd /home/omega && crush run -m tokenharbor5/deepseek-v4.1-flash:free "Reply with exactly: TOK5OK" 2>&1 | tail -2; echo "---"; crush run -m tokenharbor2/mimo-v2.5:free "Reply with exactly: TOK2OK" 2>&1 | tail -2; echo "---"; crush run -m nvidia1/z-ai/glm-5.3-flash "Reply with exactly: NVOK" 2>&1 | tail -2
Completed after 4m40s

TOK5OK
---
TOK2OK
---
NVOK

## 19. Cross-build, install, verify capability flags and docs

*2026-12-07 16:01 UTC - unknown model*

Command: cd /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega && make crossbuild 2>&1 | tail -3 && install -m 0755 bin/auto-services /home/omega/.local/bin/omega-auto-services && echo installed && python3 -c "
import json;d=json.load(open('/home/omega/.config/omega/settings.json'))
fam={f['prefix']: {k:f.get(k) for k in ('has_pricing','wire_api','tier_url','free_suffix','free_models_field')} for f in d['providers']['families']}
print('family capabilities:', json.dumps(fam, indent=1))
" && ls docs docs/user | head -20
Completed after 1m23s

cross build windows/arm64 ok
GOOS=windows CGO_ENABLED=0 go vet ./...
GOOS=darwin CGO_ENABLED=0 go vet ./...
installed
family capabilities: {
 "NVIDIA": {
  "has_pricing": null,
  "wire_api": null,
  "tier_url": null,
  "free_suffix": null,
  "free_models_field": null
 },
 "TOKENHARBOR": {
  "has_pricing": null,
  "wire_api": null,
  "tier_url": "https://tokenharbor.ai/api/cli/free-tier",
  "free_suffix": true,
  "free_models_field": null
 }
}
docs:
CLIENT-SUPPORT-RESEARCH.md
CONTEXT-MANAGEMENT.md
EXPANDED-CONTEXT.md
IMPLEMENTATION-LOG.md
README.md
TRACEABILITY.md
user

docs/user:
01-overview.md
02-quickstart.md
03-providers.md
04-clients.md
05-bridge.md
06-memory.md
07-configuration.md
08-install-update.md
09-troubleshooting.md

## 20. maria-audit-bridge-gemini

*2026-12-07 16:33 UTC - unknown model*

Audit of `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/bridge/gemini.go` against `docs/user/05-bridge.md` and `docs/CLIENT-SUPPORT-RESEARCH.md` (§3/§4a).

## 1. Perfectly done

- **Auth trio** `bridge.go:147-169` + mounts `bridge.go:140-141`: Bearer, `x-goog-api-key`, `?key` — exactly `05-bridge.md:29-32`; matches `CLIENT-SUPPORT-RESEARCH.md:281-285` (`GOOGLE_API_KEY` irrelevant, key-header path only).
- **Credential isolation** `bridge.go:266-276` strips authorization/x-goog-api-key/x-api-key before upstream; asserted by `bridge_test.go:158-162` ("Client credentials are never forwarded upstream").
- **ListModels shape** `gemini.go:45-60`: `models/<id>`, displayName, inputTokenLimit, both `supportedGenerationMethods` — serves the "live `/v1beta/models` discovery" path (`CLIENT-SUPPORT-RESEARCH.md:288-290`).
- **Request translation** `gemini.go:126-139`: systemInstruction → system message; user/model → user/assistant; empty role → user; multi-part join.
- **Generation config** `gemini.go:144-157`: maxOutputTokens/temperature/topP/stopSequences mapped correctly.
- **Response translation** `gemini.go:189-211`: candidate shape (role "model", parts[].text, index, finishReason), length→MAX_TOKENS, content_filter→SAFETY, default STOP, correct `usageMetadata` key names.
- **Method-suffix split** `gemini.go:75-80` uses LastIndex, so family-qualified `:free` ids (`tokenharbor/a:free:generateContent`) parse correctly; `stream` set upstream (`:97`, `:143`).
- **Shared rotation** via `bridge.go:291-358` (eligibility + 429/403 cooldown + next account) — same engine as the OpenAI surface, as required.

## 2. Wrong / missing (file:line + severity)

| # | Location | Issue | Severity |
|---|---|---|---|
| 1 | gemini.go:217,279-282 | Stream path buffers the **entire** upstream body (`readAll`) before writing one byte: zero incremental tokens/ heartbeats, user sees nothing until upstream completes; 5-min client timeout can kill long answers. Defeats 05-bridge.md:25 "translated SSE". | high |
| 2 | gemini.go:218,273 | 1 MiB scanner line cap; a longer chunk aborts `Scan` silently, rest of stream dropped, then `data: [DONE]` (line 273) presents a truncated answer as complete. | medium |
| 3 | gemini.go:148,151 | `if cfg.Temperature > 0` / `TopP > 0` discard explicit `0` (deterministic decoding) — provider default silently substituted. | medium |
| 4 | gemini.go:143,259 | No `stream_options:{include_usage:true}` upstream ⇒ `chunk.Usage` never present ⇒ **streamed responses carry no usageMetadata** (non-streaming does, lines 205-209). | medium |
| 5 | gemini.go:72,83,89,94,99,104,110 | All errors emitted as `{"error":"string"}`; Gemini wire shape is `{"error":{"code":<int>,"message":…,"status":…}}` — SDK/CLI surfaces blank errors on 400/404/405/503. | medium |
| 6 | gemini.go:102-106 + bridge.go:312-321 | When every account 429/403s, `forward` returns only an error ⇒ client gets 503, losing 429/Retry-After semantics (05-bridge.md:48-50 allows 429 with reason). | medium |
| 7 | gemini.go:109 | `noteFailure(accountID, resp.StatusCode)` cools the account for **any** non-2xx (e.g. a client-caused 400), contradicting the documented "429/403 cools down" rule (05-bridge.md:48; AGENTS.md repeat in `bridge.go:229` too). | medium |
| 8 | gemini.go:17-19,161-169 | `geminiPart` is text-only: `inlineData` (images), `fileData`, `functionCall`/`functionResponse`, `thought`/`thoughtSignature` are silently dropped — multimodal turns degrade to empty content instead of erroring; tool/thought history can't round-trip. | medium |
| 9 | gemini.go:130-139 | Role switch handles only user/model; Gemini `role:"tool"` passes through as `role:"tool"` with no `tool_call_id` ⇒ upstream 400. | low-medium |
| 10 | gemini.go:273 | Emits OpenAI-style `data: [DONE]`, not part of the Gemini streamGenerateContent protocol (ends on finishReason chunk) — strict parsers may choke. | low-medium |
| 11 | gemini.go:71-80 | No `GET /v1beta/models/{model}` (405) and query string ignored except auth: no `alt=sse` handling; a `:free` id without method suffix misparses (`method="free"`) → misleading 404. | low |
| 12 | gemini.go:55,210,249 | Polish: `outputTokenLimit` hardcoded 8192 for all models; `modelVersion` reports bare upstream id instead of the requested Gemini id; final finishReason event emits an empty `parts:[{"text":""}]`. | low |

## 3. Expansion ideas

1. **True incremental SSE**: stream line-by-line (no `readAll`), emit each Gemini chunk as it arrives, translate upstream mid-stream errors into a Gemini error event.
2. **Canonical Gemini error envelope** helper for every `writeJSON` error path, propagating upstream status + Retry-After (fixes rows 5-6).
3. **Multimodal + tools**: `inlineData` → OpenAI `image_url` data URL; `functionCall`/`functionResponse` → tool calls/messages; `tools`/`toolConfig` translation.
4. **Streaming usage + thinking**: enable `stream_options.include_usage`, emit `usageMetadata` (with `thoughtsTokenCount`) only on the final chunk; map `generationConfig.thinkingConfig` / Antigravity `--effort` (low..xhigh) to upstream `reasoning_effort`.
5. **More Gemini surface**: `?alt=sse` respect, `:countTokens`, `GET /v1beta/models/{model}` metadata (research §4a gateway features).
6. **Policy fix + tests**: cool only on 429/403/402/503 (align AGENTS.md); add a `streamGenerateContent` end-to-end test (multi-chunk, truncation, usage) — none exists in `bridge_test.go` (only generateContent + models list, lines 111-196).

## 21. cindy-audit-bridge-rotation

*2026-12-07 16:39 UTC - unknown model*

Audit complete. Read-only; nothing edited. Note: `catalog_test.go` does not exist (only `bridge_test.go`, `bridge.go`, `catalog.go`, `gemini.go`, `mcp.go`). Paths below are under `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/bridge/`.

**(1) Perfectly done**
- Tier/limit semantics match the daemon exactly: zero `LimitUntil` + set `LimitKind` ⇒ indefinitely limited (bridge.go:349, catalog.go:103; mirrors `service.go:661`, `tier.go:183-185`). Daemon persists quota limits with `LimitUntil=ResetAt`, which may be zero — bridge handles it consistently.
- Account- and model-level limit gating exists and is applied in both `eligible()` (bridge.go:349-354) and `RefreshCatalog` (catalog.go:103-108).
- Exhaustion/plan/free checks are enforced per request, not just at catalog build (eligible re-reads state per call — bridge.go:335). Free-model allowlist matching handles `:free` suffix both directions (`containsModel`, bridge.go:126-133).
- Rotation loop in `forward()` truly rotates on 429/403 with cooldown + per-request re-pick (bridge.go:291-322), and `noteSuccess` clears the cooldown.
- Catalog dedups `family/model` ids deterministically (slice order, then `sort.Strings`, catalog.go:110-127); `resolve()` maps family-qualified ids exactly; upstream headers/auth are properly scrubbed (`copyClientHeaders`, bridge.go:266-276).
- Test coverage for the core path exists (`bridge_test.go`: exhausted-skip, cooldown rotation).

**(2) Wrong / missing**

- `noteFailure` penalizes accounts for client errors — **High**. bridge.go:228-230, gemini.go:109, mcp.go:85: any non-2xx (400/404/422/500) calls `noteFailure`, benching the account for the full `BridgeCooldown`. Only 429/403/network should cool down; 4xx client bugs should not touch rotation state. `forward()` itself only rotates on 429/403 but the handler still punishes everything else.
- Cooldown is account-global and model-blind — **High/Medium**. bridge.go:389-398: one 429 on `model-A` cools the account for *all* models, while the daemon correctly persists model-scoped limits (`SetModelLimit`). Bridge ignores per-model scope for its own cooldown.
- Catalog lists models that `eligible()` rejects — **Medium**. catalog.go never checks `ModelsEnabledKnown && !ModelsEnabled` nor the `FreeModels` allowlist (bridge.go:340-345 has both). `/v1/models` advertises unusable models.
- Total catalog loss on refresh failure — **Medium**. catalog.go:84-88: on fetch error the account contributes nothing; if all fetches fail, `s.catalog` is replaced with an empty list. No stale-on-error retention.
- Client-error/500 responses returned to caller never try the next account — **Medium**. bridge.go:312 only rotates 429/403; a 502/503/500 ends the request with status+account punished (see first bullet) instead of failing over.
- `Retry-After` ignored — **Medium**. Fixed `cfg.Cooldown` only (bridge.go:390); daemon prober honours it (`probe.go:502`). Bridge should at least parse `Retry-After` on 429.
- Cold-start herding / no fairness — **Medium**. `least_used` uses a lifetime counter with `SliceStable` and no decay/jitter/tiebreak (bridge.go:370-375); at startup all usages are 0 so the first configured account always wins until it accrues usage.
- `round_robin` uses one global counter key `""` — **Low/Medium**. bridge.go:363-367: interleaved families/models share the index; rotation isn't per-model or per-family, and `rrIndex` grows forever.
- Paid path ignores `ModelsEnabledKnown/ModelsEnabled` — **Low/Medium**. bridge.go:346-348 checks `OnPlan`/`PlanExhausted` only; free path checks `ModelsEnabled`. Inconsistent gating.
- Bare-id resolution is ambiguous but documented as "unambiguous" — **Low**. bridge.go:242-247: first catalog match wins regardless of ambiguity; comment lies.
- Per-request disk reads — **Low/Perf**. bridge.go:335,351-354 + catalog.go:22,35: `os.ReadFile`+`json.Unmarshal` of two state files per account per request; no mtime cache. Hot path will hammer disk.
- `StartCatalogRefresher` uses the ctx passed at call time for refresh errors (`_ = s.RefreshCatalog(ctx)`) — **Info**: errors are swallowed, no logging of consecutive failures (catalog.go:173).
- `catalog_test.go` missing — **Low**. Rotation/cooldown/eligibility are covered only in `bridge_test.go`; catalog refresh/filter logic (free policy, limit filtering, failure fallback) is untested.
- `handleLimits` exposes account-level limits only — **Info/Low**. No per-model limits, `FreeModels`, or bridge-side cooldowns surfaced (bridge.go:401-426).

**(3) Expansion ideas**
- Fairness: per-(family,model) rotation keys for round_robin; decay or windowed usage counters (e.g., EWMA) for `least_used`; randomized jitter / shuffled tiebreak among equal-usage accounts; weighted least-connections based on in-flight requests rather than lifetime successes.
- Cooldown: honor `Retry-After` (and `X-RateLimit-Reset`) for both account and model scope; separate durations for 429 vs 403 vs 5xx vs network; exponential backoff with cap; persist cooldowns across restarts; half-open probe after cooldown instead of hard gate; single-flight probe for limited keys.
- Scoring: penalize by remaining-quota fraction (`UsedPct`/`PlanUsedPct` persisted in account state) rather than raw request counts; deprioritize accounts near 100% even before `PlanExhausted` flips.
- Metrics: per-account counters (requests, 2xx/4xx/429/5xx, rotations, cooldown-remaining, catalog size/last-refresh-age, eligible-count per model); expose on `/healthz` or a `/metrics` endpoint; log rotation decisions with reason.
- Correctness: stale-on-error catalog retention; refresh `FreeModels`/`ModelsEnabled` filtering into `/v1/models`; model-scoped bridge cooldowns; rotate-on-5xx with failover; distinguish permanent (401/403 auth) from transient errors; surface per-model limits in `/v1/limits`; add `catalog_test.go`.
- Efficiency: mtime/size-cached state reads (or in-memory watcher) instead of per-request file I/O; singleflight catalog refresh; return `Retry-After` to clients when `no eligible account`.

## 22. betty-audit-tiers

*2026-12-07 16:42 UTC - unknown model*

Audit complete (read-only; nothing edited). Repo: /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega

**Instruction recap:** tool must (a) know if an API key is pro, (b) mark models free/pro, (c) free keys register free models only, (d) configurable to register both.

**1) Done right**

- Key-tier detection: `probeAccountTier` (internal/autosvc/tier.go:119-185) calls the provider `TierURL` (e.g. Token Harbor `/api/cli/free-tier`), maps `on_plan`→Pro/Free, persists per-account `AccountState` (tier, plan, exhaustion, reset time, free-model list, 0600 file). NVIDIA-style families with empty `TierURL` are classified free without a request (tier.go:194, defaults.go:98-100).
- Exhaustion/limit derivation: free/plan/both-exhausted → `LimitKind=quota` + `LimitUntil` from `reset_at` (tier.go:172-184).
- Registration gate: `allowedModels` (service.go:610-632) — free models always eligible (subject to account), paid models only when `ModelsPolicy=all` AND account `OnPlan && !PlanExhausted` (via `CanServe`, tier.go:71). Called in both the full cycle (service.go:447) and the lightweight model-list refresh (service.go:312). Free key + policy "all" still gets zero paid models. Default policy is `free_only` (settings/defaults.go:71); validated to `free_only|all` (settings/validate.go:135); bridge policy inherits with override (settings/settings.go:392-401, defaults.go:203).
- Pro-exhausted/free-exhausted: pro key with exhausted plan loses paid models; free-exhausted account loses free models; `TierRecheckInterval` (1h default) bounds re-probe rate; failed probes keep previous state (tier.go:204-211) so a transient outage can't demote a key.
- Model marking: catalog entries get `Free` flags from `:free` suffix or all-zero pricing (probe.go `catalogEntry.isFree`, mark at probe.go:301); bridge catalog entries carry `Free` (bridge/catalog.go:117-118); daemon allowlist writers use the same classification.
- Tests exist and pass structurally: `TestTierProbeDetectsPlanAndQuota`, `TestAllowedModelsPolicy`, `TestCanServeRespectsModelsEnabledAndFreeModelList` (limits_test.go:16-53, 131-154, 156-181).

**2) Wrong / missing**

- **HIGH — false `models_enabled=false` when the field is absent.** `tierPayload.ModelsEnabled` is a plain `bool` (tier.go:114); `probeAccountTier` then sets `ModelsEnabledKnown=true` unconditionally (tier.go:159-160). A tier payload without `models_enabled` decodes as false → `CanServe(free)` returns false (tier.go:58-60) → a healthy free key silently registers zero models. Use `*bool` like `PlanName`, only set Known when present.
- **HIGH — `refreshAccountTier` keeps a stale Pro tier forever on persistent probe failure** (tier.go:204-211). If the previous state exists, it's returned with no max-age check; a lapsed/down plan + a broken `TierURL` keeps the key "pro" indefinitely, so paid models stay registered indefinitely (allowedModels trusts OnPlan). Add a staleness cap (demote to TierUnknown / stop honoring OnPlan after N failed probes or N×TierRecheckInterval).
- **HIGH — bridge serving path ignores the stricter daemon gates.** `internal/bridge/catalog.go:85-118` re-implements free/pro gating but only checks `FreeExhausted` / `OnPlan`/`PlanExhausted` / policy. It ignores `ModelsEnabledKnown/ModelsEnabled` and the per-key `FreeModels` allowlist that `CanServe` enforces, and it doesn't handle `TierUnknown`. A key the daemon refuses free models still gets them via the bridge. Also duplicated (not shared) gating logic → guaranteed drift; bridge even has a different free heuristic (`!FreeSuffix` ⇒ free) than the daemon (`HasPricing`/`:free`/zero pricing).
- **MEDIUM — `FreeOnly` provider flag is dead in the production path.** `Prober.SetFreeOnly` (probe.go:106) is called only from tests; no `NewProber` call site passes it (service.go:303,423,667), despite the comment that paid routes must never reach an allowlist (probe.go:66-69). Filtering relies solely on `allowedModels`; confusing/misleading, and one policy-slip away from leaking paid routes.
- **MEDIUM — unknown pricing fallback is inconsistent.** When pricing is absent and `hasPricing=true`, only a `:free` suffix counts as free (service.go:615-617); zero-priced free models are caught by `catalog.Free`, but a free model with neither suffix nor zero-price entry vanishes for free keys with no warning. Conversely the `HasPricing=false` branch marks *everything* free — fine for NVIDIA, but a pricing-less paid model on such a family registers as free. Document or key off an explicit free list.
- **LOW — policy is global, not per-key.** `ModelsPolicy` is one daemon-wide setting; no per-family/per-key override to, e.g., register paid models only for one pro key. "Configurable to register both" is satisfied only globally (all pro keys). 
- **LOW — `LimitKind` without reset time becomes a silent permanent blocklist in the bridge** (`LimitUntil.IsZero()` ⇒ skip forever, catalog.go:103) while the daemon path (`allowedModels`) ignores `LimitKind` entirely — daemon allowlist and bridge catalog can disagree on a quota-exhausted account until the next probe flips the flag. Inconsistent source of truth.
- **Tests:** `limits_test.go:179` contains `pro.CanServe(true, "x") == false && false` — dead expression, asserts nothing. Missing coverage: pro+`PlanExhausted`+policy `all` (must exclude paid); free key+`all` (paid excluded); `refreshAccountTier` failure/staleness branch; `CanServe(false)` on TierUnknown; payload without `models_enabled`; `allowedModels` with explicit `Free[id]=false` + `:free` suffix; end-to-end "free key, policy=all ⇒ zero paid models in allowlist". No `tier_test.go` exists.

**3) Expansion ideas**

- Single shared eligibility function (e.g. `Eligible(catalogEntry, AccountState, policy)`) used by daemon, bridge, deepai and zed writers — kills the three drifting copies.
- `models_enabled: *bool` + explicit `activated` handling; surface "key blocked by provider" as a first-class status in status/report output.
- Per-family policy override (`providers.families[].models: free_only|all`) so one pro Token Harbor key can register paid while NVIDIA stays free-only.
- Tier snapshot metrics/logging on every demotion/promotion and a `tier status` CLI (plan, used_pct, reset_at, models enabled) — cheap observability for the exact failure modes above.
- Fail-closed grace window: on repeated tier-probe errors, age out `OnPlan` after N hours instead of trusting it forever.
- Write `Free`/`pro` into client configs (Zed/opencode/Crush `.rc`) as metadata/comments so downstream tooling can mark models, not just gate them.
- Property-based test of `allowedModels` across (policy × account state × pricing presence) matrix; record `free` flags in state to diff catalog marking over time.
- Honor `activated` (currently parsed but unused, tier.go:111) or remove it.
- Bridge: reuse `AccountState.CanServe` instead of re-checking, so `FreeModels` / `ModelsEnabled` are enforced at serve time too.

## 23. candice-audit-memory

*2026-12-07 16:42 UTC - unknown model*

Audit of `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/memory/memory.go` (+ `memory_test.go`, `internal/mcp/memory_tools.go`). Tests pass, including `-race`. Line refs are memory.go unless prefixed `tools:`.

**(1) Perfectly done**
- Hidden, unique, per-session `.omega` layout: 0700 dirs (108–115), self-ignoring `.gitignore` with `*` (117–122), 0600 ledger/checkpoint/index via atomic temp+rename+fsync (205–228), session id sanitized against path traversal (126–140), ledger path `PROGRESS-<session>.md` (143–145).
- Checkpoint JSON schema + 256 KiB cap (452–467), append-only ledger with stable ids via `nextID`, in-place Goal replacement, atomic writes everywhere, per-Store mutex; in-process concurrency test passes under `-race`.
- Redaction applied on the write path (202) and to all Compact inputs (415, 421, 439–444, 447, 454); ledger-at-rest is redacted.
- Config plumbed end-to-end (settings/env/validate/bridge/media-mcp) with defaults matching the doc (AfterTurns 20, Pct 70, TokenLimit 90000, KeepTurns 5, ToolCap 8192); disabled mode hides tools (tools:33–67); `context_status`/`context_compact` exist; checkpoint ids (CP<n>) and metrics emitted; search covers ledger + checkpoint JSONs.

**(2) Wrong / missing**

HIGH
- Redaction leaks via in-memory doc: `remember()` marshals the *unredacted* doc into index.json (590–610; called at 274/287/474) → secret goals/entries land in `index.json`. `Compact` returns `DigestLocked(doc)` built from the unredacted doc (495, 506–531) → secrets returned to the agent. Fix: redact before both (or reuse on-disk read).
- Cross-process corruption: no flock; `cmd/media-mcp/main.go:115` and `internal/bridge/mcp.go:29` both register these tools with `root=""` → both use session `default` on the same `.omega`. Read-modify-write on the ledger and index.json (598–600) races across processes → lost entries, duplicate CP ids. In-process mutex gives false confidence.
- Invariant verification is post-hoc and weak: items are persisted (468–473) *before* the check (476–490) runes, and pass/fail uses substring `Contains` anywhere in the file (not section-scoped, false-positives on coincidental matches). On failure the ledger/checkpoint are already durable — "keep the old context" (contract §3.3.5) is not honored beyond the error return. Verify before writing, against the parsed doc.
- System-prompt steering (contract req 3) is absent: `Instructions` (613) is only exposed as a `memory_instructions` tool; nothing injects it into any system prompt anywhere (grep confirms zero injection sites). Steering depends on the model choosing to call a tool it has no prompt telling it to call.

MED
- `Status` trigger uses raw `turns`, not turns *since last checkpoint* (contract §3.3) (360–378); checkpoint count is available but unused.
- Ledger has no size cap — contract requires 1 MiB (write() 191–203, Append 252); ledger grows unboundedly. `digest`/`DigestLocked` cap = `TokenLimit*4` = 360 KB, i.e. effectively untruncated, and byte-slice truncation splits UTF-8 (334–339, 524–529). Contract wants a small digest.
- `Strategy`/`Model`/`KeepTurns`/`ToolCap` are stored but never used — no deterministic-extractor fallback, no summarizer call, no `summary_max_tokens` rejection (contract §3.3.2/§4). Only 256 KiB cap exists.
- Checkpoint filename `CP<n>-<session>.json` (467) deviates from contract `CP-<session>-<n>.json`.
- `memory_search`: substring-only (contract: regex-safe regex search), no 8 KiB result/line cap, oversized lines returned whole, `limit>100` silently clamped to 20 (549–587); ledger read before the mutex is taken (569–573) making the lock pointless.
- `index.json` updated goal stored raw + RMW race between sessions sharing the file (no per-file lock), and best-effort writes swallow errors silently (598–609).

LOW
- `nextID` breaks out of the field scan on the first prefix match even when `Atoi` fails (243–244) — a `D1x` token earlier on the line suppresses detection of a later `D9`; use continue-on-error.
- `appendAll` ids map keyed `section+item` — duplicate identical items overwrite each other's id (430).
- Redaction gaps: `thk_live_` only, not generic `thk_` (77); no `sk-ant-`, no `-----BEGIN ... PRIVATE KEY-----`, no `token=`. Redact is opt-out via `Redact:false` honored, good, but index.json path (above) bypasses it.
- Invariant failure path (`Compact` error) leaves orphaned checkpoint JSON if `s.write` fails after 468 (checkpoint written, ledger not).
- Checkpoint write precedes ledger write; failure ordering leaves inconsistent artifacts (no cleanup).
- `openStore` test (`memory_test.go:11`) uses `session-a` only — no cross-session/cross-process test; no test for `remember` redaction, caps, or Status-since-checkpoint.
- `<!-- omega:meta ... -->` uses `%q` Go quoting, not valid JSON as the contract's meta example shows (194).
- Digest includes Goal joined with single space — multi-line goal pre-normalized, fine, but Digest emits unredacted content when fed raw doc (see HIGH).
- `Open` hard-fails on `Chmod` errors (Windows degradation, contract §6) (112–114).
- Missing `progress_update` tool (contract §3.5) — only `SetGoal` for in-place updates; Plan/Facts/Decisions/Questions can't be updated, only appended.

**(3) Expansion ideas**
- Add flock (or `O_EXCL` lock file per session) around the read-modify-write cycle; namespace session by client/connection so the two registrations don't collide on `default`.
- Verify-then-persist compaction: build doc → check invariants in memory → single atomic ledger write → then write checkpoint; on any failure, leave disk untouched.
- Enforce the 1 MiB ledger cap with an auto-digest rollover (archive oldest checkpoint-referenced lines to a `summaries/` blob) — keeps append-only semantics while bounding growth; add optional "keep last N checkpoints" retention knob (contract §6).
- Make digest budget a first-class setting (e.g. `digest_max_tokens`, default ~500) with rune-safe truncation; compute Status from turns-since-last-checkpoint stored in the checkpoint record.
- Inject `Instructions` into the actual system prompt when memory tools are registered (bridge + media-mcp), keeping ≤200 tokens; gate on `Enabled`.
- Redact-with-sharing: single `redact` used by write path, digest, index, search hits; add the missing secret families and a fuzz/corpus test of redaction; add `remember()` redaction regression test.
- Implement `progress_update` (toggle Plan checkboxes, supersede a Decision by id) and honor `Strategy=deterministic` as the specified fallback when no summarizer/model is configured.
- Search: regex mode with RE2 safety, per-hit and total byte caps, store section name in `Hit`, and return byte-bounded output (8 KiB).
- Per-checkpoint manifest in index.json (id, ts, tokens dropped) so `memory_search` can rank and `progress_read` can list CP history without globbing.
- Add `go test -race` to CI and a cross-process concurrency test (two `Open` handles on one root appending simultaneously) to lock in the fix for the HIGH race.
- Wire a real retention/GC sweep for orphaned `summaries/CP*.json` older than N days or beyond N checkpoints, plus metrics (compactions, rejected compactions, bytes dropped) surfaced via `context_status`.

## 24. celeste-audit-updater

*2026-12-07 16:42 UTC - unknown model*

Audit complete (read-only; nothing edited; repo is NOT a git repo here). Findings below.

**Target checked:** `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/{internal/updater,internal/installer,cmd/release-manifest,Makefile,dist/1.0.0}` + update wiring in `internal/autosvc/{updatecmd.go,cli.go,config.go}`. `.github/workflows/release.yml` **does not exist** (no `.github/` at all).

**(1) Perfectly done**
- Atomic replace on Unix (`replace_unix.go`: temp file + fsync + `os.Rename` over running image; running process keeps old inode — zero cycle interruption). Windows `.stale` rename strategy is the correct primitive (`replace_windows.go:17-40`, with retry on sharing violation).
- Checksum-required-by-default: `artifact.SHA256` enforced in `Apply` when `require_checksum` (default `true`, `internal/settings/defaults.go:158`); hex compare, streamed hash of a size-capped download (`apply.go:30-62`).
- Manifest fetch is bounded (2 min client, 8 MiB limit; `manifest.go:61,84`); 512 MiB caps on archive/binary reads (`apply.go:53,143,161`); path traversal impossible in `isBinaryName` (uses `filepath.Base` + prefix match, `apply.go:173-181`).
- Auto-update only fires from the idle `select` loop between cycles (`internal/autosvc/cli.go:476`), never mid-probe/mid-fix; re-exec on Unix keeps PID → systemd/launchd see no stop/start.
- Unix re-exec = `syscall.Exec` same PID/args/env (`reexec_unix.go`); Go sets CLOEXEC on sockets, so re-bound listeners are safe.
- Snapshot `.previous` kept before replace (`apply.go:114-123`); rollback possible by hand.
- Installer: real per-OS plans with dry-run, explicit root gate (`IsPrivileged`), per-user mode (Linux user unit / macOS LaunchAgent / `--user`), unit hardening (UMask=0077, MemoryMax, task limit), failure-action recovery on Windows (`sc.exe failure ...`), systemd `daemon-reload`/`enable --now`, launchd `bootstrap`/`bootout` — all coherent. `release-manifest` emits valid `latest.json` + `.sha256` sidecars; `make dist` cross-builds 6 platforms CGO=0 with checksums; verified `dist/1.0.0/` contains all 6 archives + manifest.
- `CompareVersions` handles leading `v` and prerelease-vs-release ordering; prerelease allowed only if `allow_prerelease`.

**(2) Wrong / missing (file:line — severity)**
1. `internal/updater/apply.go:100-111` + `cmd/release-manifest/main.go:69-77` — **High.** Artifacts carry no `url`; `resolveArtifactURL` only works when `manifest_url` points directly at the `latest.json` *asset* (`.../download/vX/latest.json` → base+name). If `manifest_url` is the GitHub API endpoint (explicitly supported by `FetchManifest`, `manifest.go:96-118`), derived URL is `https://api.github.com/repos/o/r/releases/<file>` → 404; auto-update silently broken in the advertised GitHub mode. Fix: have `FetchManifest` return the resolved base/asset URL, or embed per-platform `url` in the manifest.
2. **`.github/workflows/release.yml` missing entirely — High.** No CI builds `dist/`, runs `release-manifest`, uploads `latest.json`+archives to a GitHub Release, so the updater has no published release to consume; "dist" was built by hand (`dist/1.0.0/latest.json` says `built_by: devel (unknown, unknown)`). Also no version/tag validation, no provenance/signing step.
3. **No authenticity beyond checksum — Medium/High.** SHA256 and binary come from the same release as the manifest; a compromised release/`latest.json` passes verification. Need cosign/signing of `latest.json` (or at least a pinned public key + Ed25519 signature) before checksum is meaningful. `manifest.go:91` also accepts any JSON with `version`+`platforms` — not schema-validated (Size/SHA256 not type/range-checked).
4. `resolveArtifactURL` + `manifest.go:46-57` — **Medium.** `PlatformFromArchive` regex requires `_(linux|darwin|windows)_(amd64|arm64).(tar.gz|zip)$`; any `armv7`/`riscv64`/`.tgz` naming drift silently drops the platform from the manifest. Fine today, brittle contract, undocumented.
5. `reexec_windows.go:14-24` — **Medium/High.** Child is started detached, then `os.Exit(0)`. SCM sees the service process die; with `sc.exe failure ... restart/...` (plan_windows.go:13-14) SCM will spawn a *second* instance while the detached child also holds the singleton lock → one of them fails/exits; service state ends "running" but orphan instance is unmanaged. There is no restart-on-`.stale` handoff or SCM notification. Also `.stale` file is never cleaned: `replace_windows.go:18,38` — `os.Remove(stale)` right after rename almost always fails (running image), and the promised "scheduled cleanup on next update" (line 16) is implemented nowhere (only mention anywhere is AGENTS.md/docs).
6. `plan_darwin.go:21-23,69` — **Medium.** LaunchAgent (`--user`) writes logs to `/var/log/<label>.{log,err}`; non-root agents can't create files there → `launchctl bootstrap` fails or agent never starts. Should use `~/Library/Logs` for user agents. Also plist has no `WorkingDirectory`/`ProcessType`, and `StandardOutPath` append grows unboundedly.
7. `installer.go:100-118` — **Medium.** `Plan.Apply` writes unit/plist files but never validates (no `plutil -lint`/`systemd-analyze verify`), no rollback on mid-plan failure (daemon unit written, then `enable --now` fails → left installed-but-broken, no unwind), and no `systemctl daemon-reload` failure tolerance. Partial-install states are left behind.
8. `plan_linux.go:16-18` — **Low/Medium.** `ExecStart=%s run` unquoted; a binary path with spaces/specifiers (`%` is a systemd specifier) breaks unit parsing. Quote/escape the path.
9. `manifest.go:146-192` — **Low.** Prerelease comparison uses raw string compare (`aPre > bPre`), not semver dotted-identifier rules → `1.0.0-rc.10` sorts *before* `1.0.0-rc.2`. Also non-numeric core segments silently parse as 0 (`strconv.Atoi` error ignored).
10. `apply.go:53` + `Artifact.Size` never checked — **Low.** Advertised `size` ignored; only the 512 MiB hard cap applies. Also no fsync of the containing directory after rename (durable replace not guaranteed on crash), and `.previous` is root-readable only if umask permits — fine, but not chmod'ed like temp (0o755) on the snapshot path... actually `os.WriteFile(...,0o755)` ok. Missing dir fsync — Low.
11. `Makefile:67-82` — **Low.** `make dist` does `rm -rf dist` (destroys prior releases), bakes version from `git describe` (here: not a git repo → `devel`, observed in `dist/1.0.0/latest.json`), archives carry no LICENSE/README, and the "signed-by-checksum" comment overstates (no signing). No version format validation; `VERSION=foo` produces `omega-..._foo_linux_amd64.tar.gz`.
12. `cmd/release-manifest/main.go:69-73` — artifacts written without `URL` (root cause of #2) and without verifying archives open/extract; `latest.json` itself is unsigned. `BuiltBy` uses `version.String()` → meaningless outside git.
13. HTTPS not enforced anywhere (`manifest.go:67`, `apply.go:26`): `http://` manifest_url is accepted. Checksum mitigates corruption, not MITM of a fresh release... actually checksum blocks tampering of the *binary*, but `latest.json` over http is still MITM-able to point at attacker-controlled artifacts with matching attacker checksum → full compromise. **High** if not pinned by policy; at minimum require `https` or loopback.
14. `updater.Check` returns `Available:false` silently on any `err` in `updatecmd.go:110` path? No — err is logged/returned correctly. But `Check` returns both `Update` and error for "no artifact for platform" (manifest.go:130-133) — callers discard the update info; acceptable. Also `Check` never treats malformed `platforms` map (empty `{}`) — handled (len>0 required). `FetchManifest` doesn't follow the GitHub `latest.json` redirect with auth header stripping (sends `Accept: application/vnd.github+json` to the asset URL too — harmless).
15. No SBOM, no `goreleaser`-style idempotent release, no rollback command (`update rollback` to `.previous`), no canary/staged rollout, no metrics on update success/failure.

**(3) Expansion ideas**
- Ship the GitHub workflow: tag → crossbuild → `release-manifest` → `gh release create` with `latest.json` + archives + cosign `sign-blob`; updater verifies signature with embedded public key.
- Add `update rollback` subcommand (swap `.previous` in, re-exec); auto-rollback if the new process exits within N seconds of re-exec (health-check handshake via pipe/exit-code file before declaring success).
- Embed `url` per artifact in `latest.json` (or return the resolved base from `FetchManifest`); enforce `https://`; optional minisign/cosign verify; publish `SHA256SUMS` + `.intoto.jsonl` provenance.
- Windows: use a proper service-aware restart (SCM `SetServiceStatus(SERVICE_STOP_PENDING)` + `StartService` via `golang.org/x/sys/windows/svc`) or install with `sc.exe failure ... reboot`; implement real `.stale` GC on startup; sign the `.exe` (Authenticode) to avoid SmartScreen/lockups.
- macOS: user-scope logs to `~/Library/Logs/omega/`; add `ProcessType`, `ThrottleInterval`, `Nice`; consider SMAppService on modern macOS.
- Linux: quote `ExecStart`, add `NoNewPrivileges=yes`, `ProtectSystem=strict`, `ReadWritePaths=`, `LockPersonality`; validate with `systemd-analyze verify` before enable.
- `release-manifest`: `--require-platforms linux/darwin/windows×amd64/arm64` gate, `--version` semver check, strip `v` consistency, embed commit/date, fail if zero artifacts; skip non-regular files; stable JSON key order (already sorted).
- Make `make dist` additive (`dist/<version>/` only, never `rm -rf dist`), include LICENSE/README/SBOM, use `git describe` with explicit `VERSION` override required in CI.
- Structured update telemetry (opt-in): last check/apply/rollback result into status file; surface in `update status`.
- Platform expansion: `linux-armv7`, `freebsd`, FIPS build tag; delta/binary-patch updates (bsdiff) for metered links.
- After any successful apply, fsync the directory fd; verify freshly written file hash before rename; write `.previous` with fsync too.
- Add tests for: prerelease ordering edge cases, GitHub-API manifest mode end-to-end (httptest), `resolveArtifactURL` failure mode, Windows rename-retry logic, darwin user-agent plan (assert no `/var/log` path), installer partial-failure rollback.

## 25. joakim-audit-bridge-http

*2026-12-07 16:46 UTC - unknown model*

Audit complete. All claims verified against `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/bridge/bridge.go` (474 lines) plus wiring in `internal/settings/{defaults,validate}.go` and `internal/autosvc/bridgecmd.go`.

**(1) Perfectly done**
- Constant-time token compare via `subtle.ConstantTimeCompare` (bridge.go:163), Bearer + `x-goog-api-key` fallbacks, JSON 401.
- Credential stripping upstream: `copyClientHeaders` drops `Authorization`/`x-goog-api-key`/`x-api-key`/`api-key`/`Host`/`Content-Length` (266–276); upstream auth is overwritten with the account key (304); client query params never forwarded (URL rebuilt at 299) — no key leakage to providers.
- Hop-by-hop response headers (`Content-Length`/`Transfer-Encoding`/`Connection`) skipped before `WriteHeader` (278–288, 231–232); status passthrough incl. upstream errors.
- Server has `ReadHeaderTimeout: 10s`, `IdleTimeout: 120s` (440–441) + 10s graceful shutdown (443–448); upstream client 5min timeout with tuned transport (110–113).
- 32MB body cap (201), model-required 400 / unknown-model 404, rotation + cooldown on 429/403 (312–317), eligibility honors persisted tier/limit state (325–358), `/healthz` unauth but leaks only status+model count, default bind `127.0.0.1:8091` (defaults.go:196–199), and settings validation *requires* a non-empty bridge token when enabled (validate.go:190–192).

**(2) Wrong/missing (file:line, severity)**
- bridge.go:233 — **HIGH**: streaming passthrough never flushes (`io.Copy(w, resp.Body)` only); net/http buffers small writes, so SSE `data:` chunks are batched/delayed — breaks real-time streaming. Flush per chunk.
- bridge.go:110 — **MED**: `http.Client{Timeout: 5min}` covers body reads too; SSE streams >5min are killed mid-flight. Use a per-request deadline only for non-stream calls.
- bridge.go:437–442 — **MED**: no `ReadTimeout` on `http.Server`; slow-body clients can hold connections open indefinitely (slowloris). Safe to add since body is capped.
- bridge.go:161 — **MED**: token accepted via `?key=` query param → lands in proxy/access logs. Drop the query fallback.
- bridge.go:149–152 — **LOW**: fail-open when `AuthToken == ""`; guarded by validate.go:190 in the settings path, but standalone `bridge.New` (tests, autosvc/bridgecmd.go) silently runs open. Fail closed or log loudly.
- bridge.go:163 — **LOW**: `len(provided) != len(token)` short-circuits before the constant-time compare, leaking token length; compare SHA-256 digests instead.
- bridge.go:267–275 — **LOW**: client `Cookie` and `Proxy-Authorization` are forwarded upstream; add to strip list.
- bridge.go:201 — **LOW**: `LimitReader` truncates oversized bodies silently → misleading 400 "model is required" instead of 413.
- bridge.go:243–247 — **LOW**: comment says "unambiguous" but first bare-model match wins silently on cross-family name collision.
- bridge.go:200/177 — **LOW**: no method enforcement (GET hits `/v1/chat/completions`); `copyHeaders` keeps `Keep-Alive`/`Upgrade` hop-by-hops.

**(3) Expansion ideas**
- SSE-aware proxy: line-scanner + `Flush()` per event, forward `X-Accel-Buffering: no`, abort upstream on client disconnect.
- Per-request timeout policy keyed off `stream:true` + heartbeat for long streams; retry 5xx with backoff for non-streaming only.
- Never log headers; structured request IDs; redact tokens in error paths (503 currently echoes `err.Error()`).
- If bind ever leaves localhost: per-token rate limiting, IP allowlist, optional mTLS.
- `/v1/models` caching + ETag/HEAD; per-account latency/error/duration metrics; WebSocket upgrade passthrough if providers need it.

Net: solid auth hygiene and header hygiene; the one real production bug is unflushed streaming at bridge.go:233, with the 5-minute client timeout compounding it for long streams.

## 26. freddy-audit-limits

*2026-12-07 16:48 UTC - unknown model*

## 1) Perfectly done

- **Capture** — `probe.go:501-506` records 429→`rate`, 402→`balance` (503→provider pause instead); `retryAfterFrom` (`probe.go:127-145`) parses Retry-After seconds/HTTP-date. Copied into persisted state by `recordProbeLimits` (`service.go:635-646`, called at `service.go:523,547,570`).
- **State fields** — `ModelState.LimitKind/LimitUntil/LimitReason` (`state.go:52-57`), `AccountState.LimitKind/LimitUntil/LimitReason` (`tier.go:44-48`); setters `SetModelLimit`/`ClearModelLimit`/`PendingModelLimits` (`state.go:356-393`); account quota → `tier.go:172-185`.
- **Allowlist suppression** — `limitedMap` (`state.go:318-327`) → `metaFromState.Suppressed` (`state.go:503`) → `buildAllowlistMeta` emits `# limited model …` instead of `model add` (`state.go:580-583`). Wired into all three writers: cycle (`service.go:549`), model-list refresh (`service.go:370`), recheck (`service.go:715`), with validation excluding suppressed ids (`service.go:718`).
- **Keep monitoring till lifted** — `RunLimitRecheck` (`service.go:648-702`): probes only `PendingModelLimits` + limited accounts, clears on OK, extends otherwise, persists state, rewrites allowlist; ticker `cli.go:368-373,478-482` with gating `limitsEnabled`/`limitIntervalOr` (`cli.go:517-527`) and reload reset (`cli.go:453-458`).
- **MCP/bridge use the state** — routing skips limited account+model (`bridge.go:349-354`), catalog build (`catalog.go:103-108`), `/limits` (`bridge.go:401-425`), MCP tool (`mcp.go:109-128`), `bridge limits` CLI (`bridgecmd.go:124-137`).
- **Tests** — `limits_test.go:57-96` (429 capture + suppression), `98-129` (recheck clears + restores), `29-55` (account quota→reset time). Config plumbing complete: `settings.go:159-174`, `defaults.go:169-176`, `config.go:112-118`.

## 2) Wrong / missing

1. **HIGH** `service.go:242-277` (`WriteAllowlists`, used by `omega write-rc` at `cli.go:96-102`) builds via `buildAllowlistWithContext` (`service.go:253`) — no `allowlistMeta`, so limited models are **not** suppressed and label/free/thinking metadata is dropped. Running write-rc during an active limit resurrects the limited model into the client config. Doc comments `service.go:238-241` and `service.go:704-705` ("same rules as WriteAllowlists") are inverted vs. reality; `service_test.go:883` seeds no limits so the gap is untested.
2. **MEDIUM** `HonorRetryAfter` declared/settings/defaulted (`settings.go:169-170`, `config.go:117,325`, `defaults.go:174`) but never read — `probe.go:127-145` always honors Retry-After. Dead knob.
3. **MEDIUM** `DropLimitedModels` (`settings.go:171-173`, `config.go:118,326`, `defaults.go:175`) never read — `state.go:580-583` always drops. Dead knob.
4. **MEDIUM** `LimitAccountCooldown` (`config.go:116,324`, `settings.go:167-168`) never read. Account re-check cadence is `TierRecheckInterval` (`tier.go:198-200`), so with `LimitMonitorInterval` < `TierRecheckInterval` the ticker can no-op on accounts for multiple ticks (`service.go:660-689`).
5. **LOW** `service.go:547` and `service.go:570` both call `recordProbeLimits` — the second is redundant.
6. **LOW** `state.go:581` format `"# limited model %s (until %s)"` passes the literal `"provider limit"` — the real deadline/kind is never rendered (allowlistMeta.Suppressed is bool-only).
7. **LOW** `service.go:679` hardcodes kind `"rate"` for every failed recheck (even 402/balance or dead models); the prober's real kind is only used for `until`.
8. **LOW** Stale doc comment `state.go:351-354` describes `applyCatalogMeta` but sits above `SetModelLimit`.
9. **LOW (test gap)** No test for ticker gating (`cli.go:517-527`), no account-level lift test in `limits_test.go`, no test that write-rc preserves suppression.
10. **LOW** `cli.go:482` rewrites deepai/zed configs on every limit tick even when the recheck changed nothing.
11. Note: **`internal/autosvc/limits.go` does not exist** — logic is split across `state.go`, `probe.go`, `service.go`, `cli.go`, `tier.go`; only `limits_test.go` exists.

## 3) Expansion ideas

- Make `WriteAllowlists` call `metaFromState` so write-rc respects suppression (fixes #1).
- Honor `HonorRetryAfter`/`DropLimitedModels` in `probe.go`/`state.go`, or remove them from settings.
- Use `LimitAccountCooldown` as the account fallback when tier `ResetAt` is missing (`tier.go:183-185` leaves `LimitUntil` zero = indefinite).
- Surface active model+account limits in `omega status` (`status.go` has no limit fields today).
- Extend bridge `/limits` and MCP limits output to model-level limits (currently account-only: `bridge.go:401-425`, `mcp.go:109-128`).
- Persist `LimitReason` from probe kinds through the recheck path instead of the hardcoded `"provider limit"` (`service.go:679`).
- Add an end-to-end test: ticker → limit lift → allowlist + deepai/zed configs restored.

## 27. chuck-audit-writers-core

*2026-12-07 17:01 UTC - unknown model*

## Audit: `omega/internal/autosvc/deepai.go` + `zed.go`

Paths abbreviated as `…/` = `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/`.

### Blocker (blocks everything below)
`go build ./...` / `go test ./internal/autosvc/` fail: `…/internal/autosvc/tier.go:170,206,211,223,227,231` use `state.Failures`, absent from `AccountState` (`…/internal/autosvc/tier.go:30-49`). The package doesn't compile, so none of the deepai/zed tests run — **critical**, fix before judging test results.

### 1) Perfectly done
- **Per-provider base URLs**: `deepai.go:190-198` prefers `ClientBaseURL` → `BaseURL` → fallback; `zed.go:75-79` uses it with *no* fallback and skips URL-less providers. Covered by `tokenharbor_deepai_test.go:55-68`, `zed_test.go:125`.
- **Merge/preserve**: Zed merges at raw-message level on all three tiers (`zed.go:106-143`; test `zed_test.go:111-119` preserves theme/telemetry/ollama/foreign compat). deepai preserves top-level keys + `$schema` (`deepai.go:292-310`, test :196-201) and foreign auth entries (`deepai.go:241-243`, test :271-274).
- **Idempotency**: byte-compare short-circuit (`deepai.go:168-171`, `zed.go:149-152`), deterministic marshal + `sort.Slice` (`deepai.go:123`, `zed.go:93`); proven by mtime test `deepai_test.go:226-234` and byte test `zed_test.go:156-163`.
- **0600 / backups**: `atomicWrite(…, 0o600)` for all three outputs (`deepai.go:180,260`, `zed.go:161`), dirs 0700 (`deepai.go:172`, `zed.go:153`); backups only on real change, atomic, and `copyFile`→`atomicWrite(0o600)` (`deepai.go:450-456`) — better than `clients.go:68`'s `_ = os.WriteFile`. Verified `deepai_test.go:217-224`.
- **Gates**: disabled no-ops and "refuse to write empty" (`deepai.go:68-77,133-135`; `zed.go:49-54,102-104`), all tested. Crush rc reparse incl. quoting (`deepai.go:320-401,411-448`) is well-tested.

### 2) Wrong / missing
1. **`deepai.go:137-139` vs `141-184` — auth.json written before models.json.** A models.json failure leaves auth.json already rewritten and backed up: partial application, no two-file atomicity. *Medium.* Marshal both, validate, then write.
2. **`deepai.go:147-156` — typed re-marshal of foreign providers.** `existing` decodes into `deepaiProvider` (`deepai.go:44-50`), so any key on a *foreign* provider or model outside the struct (headers/options/cost/temperature/tools) is silently dropped — contradicts the promise at `deepai.go:29-30`. Zed does this correctly. *Medium (silent data loss).* Fix: merge `providers` as `map[string]json.RawMessage`, replace owned ids only.
3. **`deepai.go:241-243` / `zed.go:127-133` — no pruning, no ownership marker.** Removing an account (key deleted/rotated out) leaves its provider in models.json and its **literal key in auth.json** forever; "no providers" is a hard error (`deepai.go:133-135`) so it can never converge to a clean state. *Medium (stale credentials).*
4. **Neither writer calls `validateProviderEnvNames`** (`clients.go:26-47`), which codex/hermes do (`clients.go:87,147`). `deepai.go:205-226` emits `"apiKey":"$"+KeyVar`, so two providers sharing a var name get distinct literals in auth.json but one shared ref in models.json → wrong key silently; `firstExportedVarName` (`deepai.go:268-290`) never checks `isEnvName` (`env.go:356`). *Medium.* Note `clients.go`'s `<FAMILY>_AGENT_<N>` rule (`env.go:339`) would reject the legacy names these writers accept (`zed_test.go:24`: `TOKEN_HARBOR_API_KEY`) — add a relaxed unique+shape check, don't reuse verbatim.
5. **`zed.go:96-97` — literal key in settings.json, duplicated into a header.** Discards the `ref` from `deepaiKeys`, writing the literal as both `api_key` and `custom_headers.Authorization` (redundant with `api_key` for most OpenAI-compatible gateways; risks a doubled/conflicting header — verify against the installed Zed). Contrast `deepai.go:218-223`, which keeps the secret out of the file. `zed_test.go:128-133` locks both in. *Medium.*
6. **`zed.go:107-113` — plain `json.Unmarshal` on settings.json.** Zed settings are JSONC (comments allowed); a commented file yields "existing zed settings are not valid JSON" and the writer refuses to run. No comment stripper exists in the package. *Medium-high for Zed users.*
7. **`cli.go:487-489` and `cli.go:494-512` — writers not refreshed after cycles.** `RunModelListRefresh` (`service.go:384`) and `RunCycle` (`service.go:572`) rewrite `<id>-models.rc`, but `writeClientConfigs` (`cli.go:544-564`) only runs at startup (`cli.go:327`), on settings reload (`cli.go:468`) and after limit recheck (`cli.go:482`). `once` mode (`cli.go:329-334`) never refreshes after its cycle. So models discovered/removed by a probe cycle don't reach pi/Zed until a reload or a limit tick. *High — defeats the writers' purpose.*
8. **Minor**: no test asserts mode on these outputs (`service_test.go:98` covers only rc/state); `MkdirAll(0o700)` (`deepai.go:172`, `zed.go:153`) doesn't chmod a pre-existing lax dir (cf. `files.go:12-29`); deepai's hardcoded NVIDIA default (`deepai.go:76`) is a hidden default in code.

### 3) Expansion ideas
- Prune owned ids via a small state file in `cfg.StateDir`, so a removed account is evicted from models.json/auth.json/settings; turns "no providers" into a clean empty state instead of an error.
- JSONC-tolerant reader for Zed + backup rotation (keep N timestamped generations instead of one `.bak`).
- Symlink resolve before `atomicWrite` (rename breaks symlinked `~/.config/zed/settings.json`; common with dotfiles).
- Honour `WireAPI` (`config.go:50-51`): `deepaiAPI` (`deepai.go:32`) hardcodes `openai-completions`; a "responses"-shaped gateway can't be expressed.
- Emit `$VAR` refs for Zed when `KeyVar` is set, with a resolvability check.
- A `doctor`/status check reporting drift (last write time + whether the current allowlists would change the file) — would have caught #7; plus fsnotify on the rc files for immediate propagation.
- Tests: assert 0600 on all three outputs; foreign provider with an unknown extra key survives (catches #2); JSONC settings.json accepted (catches #6); duplicate `KeyVar` rejected (catches #4).

## 28. karen-audit-writers-clients

*2026-12-07 17:05 UTC - unknown model*

Audit complete. Read `internal/autosvc/clients.go` (289 lines) against `docs/CLIENT-SUPPORT-RESEARCH.md`, plus supporting code (`settings/settings.go:108-134`, `settings/defaults.go:168-174`, `env.go:339-354`, `deepai.go:321-354`, `clients_test.go`, `bridge/bridge.go:140-141`, `docs/user/04-clients.md`).

**(1) Perfectly done**
- Codex block (clients.go:93-116): exact vendor field set (`name`/`base_url`/`wire_api`/`env_key`), `wire_api="responses"` for FreeSuffix/Token Harbor, `"chat"` otherwise; deterministic sort; tables appended at file end (respects "root keys must precede tables"); merge-only delimited block; idempotent; `.bak` + 0600 + atomic write (62-78, 126-138).
- `validateProviderEnvNames` (28-47) + `isAgentCredentialVar` (env.go:339): enforces unique `<FAMILY>_AGENT_<N>` before any write, clear duplicate/malformed errors; key-file-only providers explicitly allowed.
- Hermes (142-213): config-v12 shape exactly per research — `providers.<id>` with `api`, `api_key: ${VAR}`, `discover_models: false`, explicit `models:` list from the rc allowlist; foreign keys/providers preserved; `.env` seeded with literal values at 0600, existing lines kept.
- Antigravity (219-288): global `~/.gemini/config/mcp_config.json` with stdio `{command, args:["bridge","mcp"], env}` per schema; foreign `mcpServers` preserved; `customModelsConfig` only when `gemini_base_url` set, `modelProvider:"gemini"`, `modelName = gemini-api://<bridge>/models/<family>/<model>` — matches the bridge's real model IDs (`/v1beta/models/<family>/<model>:generateContent`) and docs/user/04-clients.md:82; CLI settings at `~/.gemini/antigravity-cli/settings.json`.
- Gating: `Enabled && clientInstalled(...)` checked first in all three writers (84, 144, 221); `backupAndWrite` skips identical content, so all writers are idempotent (tested in clients_test.go).

**(2) Wrong/missing (file:line, severity)**
- clients.go:122 + 126-138 — **HIGH**: only the delimited block is replaced; a pre-existing hand-written `[model_providers.tokenharbor]` (the exact vendor snippet in research §1) outside the block is kept, so the appended block creates a duplicate table header → invalid TOML, Codex fails to start. Research §1 explicitly says "replace only the tables we own (`model_providers.<our ids>`)".
- clients.go:177 — **LOW**: KeyFile-only providers pass validation (line 35-37 `continue`) but Hermes still emits `api_key: "${}"` (invalid ref). Latent only — real providers always set KeyVar (env.go:196).
- clients.go:200-201 — **MEDIUM**: `.env` update check is `strings.Contains(env, name+"=")` — substring false positive (`XNVIDIA_AGENT_1=` matches) and, worse, a rotated key is never refreshed; stale credential silently left in `.env`.
- clients.go:150-189 — **LOW**: `yaml.Unmarshal`→`yaml.Marshal` round-trip drops comments and reorders the user's `config.yaml` keys, contradicting the file-header "preserves everything else" claim (data is preserved).
- clients.go:260 — **MEDIUM**: CLI settings path derived as two `Dir()` calls from the mcp path; correct only for the default `~/.gemini/config/mcp_config.json`. A custom `clients.antigravity.path` (e.g. workspace `.agents/mcp_config.json`) makes it write `<ws>/antigravity-cli/settings.json`. Research §4a fixes the settings root at `~/.gemini/antigravity-cli/settings.json`.
- clients.go:256-287 — **LOW**: the settings.json write is not covered by the install gating (only mcp_config.json's dir is checked) and `backupAndWrite` MkdirAll's `~/.gemini/antigravity-cli/` even if only the desktop app exists; also `modelProvider` (281) unconditionally clobbers a foreign value, violating merge-only.
- clients.go:49-60 — **LOW**: `clientInstalled` treats "parent dir exists" as installed (e.g. any `~/.codex/` dir), not actual client presence (binary/auth.json); research §4 notes verification needs the clients installed.
- clients.go:84/144/221 vs 87 — **INFO**: validation runs after gating, so a bad env-var name is silently ignored when no client dir exists.
- clients.go:269-272 — **LOW**: Antigravity swallows all `parseRCEntries` errors (Hermes at 163-168 distinguishes `ErrNotExist`); malformed rc files are silently skipped.
- clients.go:107 — **LOW**: no reserved-ID check against Codex's reserved provider ids (`openai`, `ollama`, `lmstudio`, `amazon-bedrock*`, `gcp`, research §1); a family named `openai` would collide.

**(3) Expansion ideas**
- TOML-aware Codex merge: strip pre-existing `[model_providers.<our ids>]` tables outside the managed block before appending (fixes the HIGH bug); optionally `clients.codex.set_default` to write root `model`/`model_provider` (research open question 3; currently never written — safe default).
- Register the Omega MCP server in Hermes `mcp_servers:` and Codex `[mcp_servers.omega]` too (research open question 2 — only Antigravity gets it today).
- Hermes `.env`: anchor the duplicate check to line start (`^name=`) and overwrite with the current key value so rotation propagates; quote values if keys ever contain shell metacharacters.
- Hermes: round-trip via `yaml.Node` to preserve comments/formatting instead of `map[string]any`.
- Antigravity: compute the settings path from the home dir (`~/.gemini/antigravity-cli/settings.json`), add an `only_if_installed`-style gate for the CLI dir, and only set `modelProvider` when absent; per docs/user/04-clients.md:84-88 the user must still export `GOOGLE_GEMINI_BASE_URL`/`GEMINI_API_KEY` (Antigravity loads no `.env` — research §4a) — consider a generated wrapper script or doc pointer.
- Run `validateProviderEnvNames` once in the shared caller (cli.go:555-561) before any writer instead of per-writer after gating; add reserved-ID and TOML-bare-key sanity checks on `provider.ID` (a dot/quote in an ID breaks the emitted header).
- Install gating: probe for client artifacts (`~/.codex/auth.json`, `codex`/`hermes`/`agy` on PATH) instead of directory existence; decide Windows coverage (research open question 6 — defaults already use `filepath.Join(home,…)`, so `%USERPROFILE%\.codex` should work but is untested).

## 29. sarah-audit-mcp-tools

*2026-12-07 17:05 UTC - unknown model*

## Audit: memory MCP tools vs. "production ready, fast, multithreaded" + context-management spec

**(1) Perfectly done**
- Registration: `cmd/media-mcp/main.go:115` and `internal/bridge/mcp.go:29` both call `RegisterMemoryTools`; disabled config = no tools (no behavior change) — `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/mcp/memory_tools.go:32-65`
- All 7 handlers return typed outputs and `nil, Out{}, err` on every failure path; schemas use jsonschema tags; `session` input is sanitized (`memory.go:126-140`) so no path traversal; store map guarded by mutex, per-session `sync.Mutex` in `Store` (`memory.go:85,261,280...`) — no global lock, tools run in parallel
- Atomic temp+rename writes with fsync + 0600, dir 0700 + self-`.gitignore`, secret redaction on every write path, 256 KiB checkpoint cap, compaction loss-invariant check, search hit cap (20/100) — `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/memory/memory.go:205-228,464,476-490,554-556`
- Bridge side: `resolve`/`Catalog` under RWMutex, rotation with 429/403 cooldowns, 16 MiB body cap, upstream key never echoed; `go vet` clean on all three packages

**(2) Wrong/missing — file:line + severity**
- HIGH — cross-session data leak: `memory_search` globs **all** `summaries/*.json`, so session A reads session B's checkpoints — `internal/memory/memory.go:574` (spec promises per-session isolation, CONTEXT-MANAGEMENT.md:226)
- MED — wrong error path: `progress_read(section="plan")` on an empty-but-valid section returns `unknown section` error instead of empty — `internal/memory/memory.go:297-301`
- MED — silent failure in bridge `chat`: `json.Unmarshal` error discarded and zero `choices` yields empty `text` with nil error — `internal/bridge/mcp.go:97-102`
- MED — shared `index.json` read-modify-write has no cross-session lock; concurrent sessions clobber each other's entries — `internal/memory/memory.go:590-609`
- LOW — doc-promised caps missing: ledger 1 MiB cap and 8 KiB search-output cap never enforced (only checkpoint 256 KiB) — `docs/CONTEXT-MANAGEMENT.md:165` vs `memory.go` (absent)
- LOW — `progress_update` (in-place edit of Plan/Decisions/Facts/Questions) from the spec's tool table is not implemented; only `progress_set_goal` — `memory_tools.go:49-52` vs `docs/CONTEXT-MANAGEMENT.md:159`
- LOW — `progress_append` accepts `goal`/`checkpoints` sections, letting clients forge CP ids / lines wiped by next SetGoal — `memory.go:252-256` (validates against `sectionTitles`)
- LOW — unsynchronized `s.accounts` iteration in `mcpLimits` and `noteSuccess/noteFailure` (`internal/bridge/mcp.go:112`, `bridge.go:378-398`); safe only because the map is immutable after `New` — fragile under future live account reload
- LOW — memory root is hardwired to process cwd (`root ""` → `os.Getwd()`, `memory_tools.go:25-27`), so ledgers land in the daemon's cwd, not the client workspace; `chat` prompt has no length cap and `temperature` can't be set to 0 explicitly (`bridge/mcp.go:56-74`)

**(3) Expansion ideas**
- Scope `memory_search` to `CP-*<session>*.json` (or add `all_sessions` opt-in flag) and add a cross-session file lock (or per-session index files) for `index.json`
- Add `progress_update(id, new_text)` for in-place edits and `progress_list_sessions` via index; enforce ledger 1 MiB cap (refuse append + suggest `context_compact`) and 8 KiB hit-byte cap
- Return parse errors in bridge `chat` (include provider id + upstream status), cap prompt size, allow `temperature: 0`
- Add per-call `workspace`/`root` input on memory tools so stdio clients can target their project dir instead of server cwd; add `context_status` auto-trigger hint in `memory_instructions`
- Add MCP-level tests: concurrent mixed read/append/compact across two sessions under `-race`, and cross-session search-leak regression test

## 30. sofia-audit-settings"

*2026-12-07 17:05 UTC - unknown model*

**Audit scope note:** the tree changed under me mid-audit (`internal/settings/defaults.go`, `internal/autosvc/{config,env,clients,limits,tier,service}.go` modified 16:42–17:44 today; a third family `DEEPINFRA` was added at `defaults.go:104-112`). A transient non-compiling snapshot of `internal/autosvc/tier.go` was observed at 17:44 and is now resolved. Line refs are current-state.

**1) Done well**
- Single factory-defaults definition with XDG awareness: `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/settings/defaults.go:20-207` (DefaultsFor, config/state bases, complete tree).
- Precedence defaults→file→env, strict `DisallowUnknownFields`, missing file tolerated: `settings/load.go:19-40`; env overlay with typed errors: `settings/env.go:15-330`.
- Instant regeneration: `settings/load.go:161-163` (WriteDefaults) + `config init/--force` and `reset-defaults`: `autosvc/configcmd.go:68-79`.
- CLI surface complete: `config path|show|init|get|set|unset|validate|reset-defaults` with dot-path walking incl. array indices (213-304), strict coercion (308-328), validate-before-save (131-134).
- Realtime refresh in the daemon: `autosvc/cli.go:438-477` rebuilds Config, re-validates, new Service, resets every ticker, restarts bridge, rewrites client configs; watcher rejects invalid edits and keeps running config: `settings/watch.go:27-65`.
- Aggregated validation with URL/https policy, clamping instead of failing: `settings/validate.go:15-216`, `settings/load.go:169-244`.
- Capability flags exist on `settings.Family` (`settings.go:301-315`), are set in defaults (`defaults.go:85-112`) and propagated to runtime `Provider` for env accounts (`autosvc/env.go:101-104`); legacy-file backfill of those flags exists with a regression test (`settings/load.go:91-121`, test `settings_test.go:307-334`).

**2) Wrong / missing**
- P1 `settings/settings_test.go:41` — expects 2 families; defaults now carry 3 → `go test ./internal/settings` is red (only failing test; all others pass, autosvc config/settings tests pass).
- P2 `autosvc/config.go:42-51` — `Provider` has no `FreeModelsField`; the flag is defined (`settings.go:315`), defaulted (`defaults.go:102`) and backfilled (`load.go:115-117`) but never consumed, so `tier.go:61-68` applies the tier payload's `models` array as a free allowlist unconditionally. A family with `free_models_field: false` gets wrongly restricted. Docs claim it works (`docs/TRACEABILITY.md:22`, `docs/user/03-providers.md:18`).
- P2 `autosvc/env.go:192-207` — legacy key-file providers drop `HasPricing` and `WireAPI` → `service.go:610-622` classifies every catalog entry free (paid models registered) and `clients.go:100-106` falls back to `chat` unless the URL says "tokenharbor".
- P2 `settings/validate.go:56-77` — `tier_url` is never `secure()`-checked although the account key is sent to it (`tier.go:124-131`); `wire_api`/`free_suffix`/`has_pricing` are unvalidated, so a typo silently degrades to `chat` via the clients.go fallback.
- P2 `settings/load.go:91-121` — backfill covers 10 fields only. Omitted non-omitempty fields zero out on legacy/hand-written family entries: `enabled` → family silently disabled (`env.go:63-66`), `free_only` → paid models on Token Harbor under policy `all`, `default_max_tokens` → flag dropped. Also `exists-key && value-empty` means an explicit `""`/`false` is overwritten by the default.
- P2 live reload is daemon-only: `internal/config/config.go:105-113` (api/worker/media-mcp) and `autosvc/cli.go:71,185` (`feed` subprocess) read settings once at start — server/db/storage/job/mcp/feed changes need a process restart.
- P2 `autosvc/cli.go:60` vs `438-477` — logger built once from `logging.level/output`; reload never rebuilds it, so `AGENTS.md:48` ("log level/destination are all live") is false.
- P3 `autosvc/configcmd.go:126,160` — CLI defaults base uses `settings.Defaults(home)`, not `DefaultsFor(home, lookup)`; under XDG the CLI writes/reads different defaults than the daemon (`settings/load.go:27`).
- P3 `autosvc/configcmd.go:269-296` + `settings.Save` — `unset` deletes the key in memory but Save re-marshals the whole struct, so the file keeps the key with the default value; later default changes won't be inherited for unset keys.
- P3 `autosvc/configcmd.go:56,98,102` — `show`/`get` print the whole tree including `database.password`, `storage.access_key/secret_key`, `feed.auth_token`, `bridge.auth_token`, `providers.accounts` (`settings.go:183,323,354,363,371`, no redaction/omitempty).
- P3 `autosvc/cli.go:401-418` — `reload_interval` (and `OMEGA_SETTINGS_FILE`) is not itself live; the watcher is created once with the boot value.
- P3 `internal/config/config.go:105-117` — when a settings file exists, defaults flip vs historic env-only ones (server host `0.0.0.0`→`127.0.0.1`, db `ssl_mode` `disable`→`require`, storage `use_ssl` false→true): `config init` silently changes api/worker behaviour. `if path := settings.Path(...); path != ""` is dead (Path never returns "").
- P3 `docs/user/07-configuration.md:26` — family key list omits `free_models_field`, `default_max_tokens`, `reasoning_effort`, `primary`/`small`, `bare_first_id`, `use_global_base_url`.

**3) Expansion ideas (production)**
- Add `schema_version` + migrate-on-load so new capability fields can't zero out old files; keep strict rejecting only of truly unknown keys.
- Export `FreeModelsField` on `Provider` and gate `tier.go:161`'s `FreeModels` on it; unit test both polarities.
- Add a shared settings subscription (fsnotify + SIGHUP) so api/worker/media-mcp/feed hot-reload like the daemon; make reload interval and log level live (rebuild logger, recreate watcher).
- CLI: `config diff`, `config edit` ($EDITOR + validate + atomic rollback), `config env` (list every override), `config watch`, redaction with `--reveal`, `--json` output.
- Typed enums + consistency rules in validation (`wire_api ∈ {chat,responses}`, `free_suffix ⇒ has_pricing`, `tier_url` https).
- Use `DefaultsFor` everywhere (config CLI, tests) so XDG deployments are consistent.
- Per-family secret redaction in show/get and in status files; consider `config init --template <client>` presets.

## 31. andre-audit-credentials

*2026-12-07 17:26 UTC - unknown model*

Audit complete. Note: `internal/autosvc/env.go` (371 lines) and `keyfile.go` (78 lines) were md5-stable throughout; `internal/settings/defaults.go` was being concurrently edited (family churn DEEPSEEK→DEEPINFRA) while I read it.

**(1) Done perfectly**
- `~/.zshrc` holds all 10 keys as `<FAMILY>_AGENT_<N>`: `NVIDIA_AGENT_1..5` (all `nvapi-`, 70 chars) and `TOKENHARBOR_AGENT_1..5` (all `thk_live_`, 73 chars) — verified programmatically: 10 unique names, 10 unique values, correct prefixes, no whitespace/quote malformation.
- All 10 client aliases present (`NVIDIA_API_KEY[_2.._5]`, `TOKENHARBOR_API_KEY[_2.._5]`); each matches its `_AGENT_<N>` value exactly (10/10 MATCH). DEEPSEEK is only a comment placeholder — no broken key.
- Edge cases all handled with per-account warnings, broken accounts never take down good ones (`env.go:77-87,114-134`): unset (silent), whitespace-only, empty-after-quotes, embedded whitespace, wrong/missing family prefix, duplicate key value (per-family `seenKeys`, `env.go:73,84-88`); gaps preserved in IDs (`nvidia1`, `nvidia3`; `env.go:36-42`); quote stripping one layer only (`env.go:136-143`); CRLF trimmed (`env.go:115,296`).
- zshrc fallback is safe and never executes rc content: backticks/`$(…)`/unterminated quotes skipped (`env.go:302-304,317-322`); only `*_AGENT_<digits>` names are taken from rc/keys-file (`env.go:265-267,339-354`), so the `OMEGA_API_KEY`/`OMEGA_BASE_URL` lines also present in `~/.zshrc` cannot redirect the daemon; precedence process env > `OMEGA_KEYS_FILE` > rc (`env.go:243-273`). Reads 6 rc files (zsh+bash+sh) via `os.UserHomeDir`/`filepath.Join` → Linux/macOS/Windows OK; Windows additionally covered by `OMEGA_KEYS_FILE`/`setx` (deploy/README.md:74-75) and the perm check skips Windows (`files.go:88-93`).
- Agents keep working: legacy key files still honored but only for families with no env account, so env/rotated keys always win (`env.go:145-160`); `keyfile.go:9-55` parses `export KEY=…`, quotes, inline comments, 1 MiB cap (`files.go:71-86`), last-assignment-wins; `keyfile.go:57-78` falls back to the file at probe time.
- `go test ./internal/autosvc/` passes (9 env/keyfile tests cover every case above); `go vet` clean.

**(2) Wrong/missing**
- `internal/settings/settings_test.go:40-41` expects 2 families, defaults now define 3 → `go test ./internal/settings/` FAILS (`families = 3`). Severity: medium (test not updated when a family was added; repo was mid-edit).
- `internal/autosvc/env.go:130` — families with empty `KeyPrefix` (e.g. the new DEEPINFRA entry in `defaults.go:103-110`) accept any string as a key, so a "wrong" key is probed instead of skipped. Severity: medium.
- `internal/autosvc/env.go:74-75` — scan only queries canonical `…_AGENT_<1..max>`; `NVIDIA_AGENT_0`, `_01`, `_100` (>max), `_X` in zshrc are silently ignored with no warning (confirmed by `env_test.go:76-79`). Severity: low.
- `internal/autosvc/env.go:84-87` — duplicate detection is per-family; a key duplicated across two families sharing a `KeyPrefix` would be probed twice. Severity: low.
- `internal/autosvc/keyfile.go:68-71` — hardcoded fallback var name `NVIDIA_NIM_API_KEY` is wrong for any non-NVIDIA family if a `Provider` ever has `KeyFile` without `KeyVar` (currently unreachable; `env.go:177` always sets it). Severity: low.
- `internal/autosvc/keyfile.go:22-27` vs `env.go:301` — `readKeyFile` handles `export` but not `declare -x`/`typeset -x`; inconsistent. `keyfile.go:51-53` reports "not found" also for present-but-empty. Severity: info.

**(3) Expansion ideas**
- Surface warnings in `omega-auto-services status` output and add a `doctor` command listing each discovered/skipped account with its reason; warn on non-canonical/unknown-family `*_AGENT_*` vars found in rc/keys-file (`AGENT_0`, `AGENT_01`, `AGENT_100`, `COARENA_AGENT_1`).
- Per-family key validation beyond prefix (charset/length regex in `settings.Family`) for families without `KeyPrefix`; cross-family duplicate map.
- More auth layouts: per-account `<FAMILY>_AGENT_<N>.env` files or a keys directory (reuse `readKeyFile`), systemd `LoadCredential=`, Windows Credential Manager / macOS Keychain backends, safe `$OTHER_VAR` resolution against already-parsed plain vars.
- Alias drift check: warn if `NVIDIA_API_KEY` alias in rc disagrees with `NVIDIA_AGENT_1` (daemon ignores aliases by design, so drift is invisible); case-insensitive credential matching on Windows (process env is case-insensitive there, `shellEnv` map is not).

## 32. jacopo-audit-crossplatform

*2026-12-07 17:33 UTC - unknown model*

Audit complete. Note: the tree was being edited concurrently while I worked (e.g. `internal/bridge` failed to compile at ~18:20, `internal/settings/settings_test.go` changed under me); every finding below was re-verified against the current file contents and mtimes of all cited files (all stable since ≤17:07).

## (1) Perfectly done

- `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/lock_unix.go` + `lock_windows.go`: clean `//go:build` split, `flock(LOCK_EX|LOCK_NB)` vs `LockFileEx(LOCKFILE_EXCLUSIVE_LOCK|LOCKFILE_FAIL_IMMEDIATELY)` with correct byte-range args (low=1,high=0) mirrored in `UnlockFileEx`; both map the platform "busy" error to `ErrLockBusy`; `Unlock` is nil-safe and idempotent (`l.file = nil`); lock is released at process death on both OSes. `TestFileLock` (`internal/autosvc/files_test.go:115`) exercises busy + reacquire.
- `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/updater/replace_windows.go`: rename-to-`.stale` (Windows can rename a running image) + restore-on-failure; comment about deferred cleanup is accurate. `autosvc/replace_windows.go` correctly handles the two failure classes Unix never has (read-only dest, `ERROR_SHARING_VIOLATION`) plus a non-destructive last-resort.
- SQLite: single import site (`internal/autosvc/mediafix.go:18`), no other driver anywhere; `sqliteDSN` escapes `%`, `?`, `#` before building the URI (a genuinely subtle bug class that is handled); `internal/autosvc/sqlite_portable_test.go` asserts the CGO-free driver plus `journal_mode=wal` and `busy_timeout`, and the Makefile comments warn against reintroducing CGO.
- `internal/settings/zedpath_unix.go` / `zedpath_windows.go`: XDG on Linux/macOS, `%APPDATA%\Zed` on Windows, documented fallback; `zedpath_test.go` branches on `runtime.GOOS` for both.
- `internal/autosvc/files.go:91` skips the key-permission warning on Windows (mode bits are synthesized) — no false-positive warnings; `internal/autosvc/helpers_test.go:345-380` (`assertPerm`/`testHome`/`testPath`) are genuinely Windows-aware, not just skips.
- `make crossbuild` verified locally: 6/6 OS/arch pairs build with `CGO_ENABLED=0`, then cross-`go vet` for windows and darwin clean; CI runs it plus `make dist` + manifest assertions (`ci.yml:103-120`).

## (2) Wrong / missing

1. **HIGH — `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/.github/workflows/ci.yml:82, 134, 144, 27, 45`** (test, build, audit, lint, vuln jobs): no `working-directory: omega`, but the repo root has no `go.mod` (module `omega` lives in `omega/`). Verified: `go test ./...` from the root → "directory prefix . does not contain main module". Only `crossbuild` sets the working dir. All five jobs fail at setup, so **tests/lint/vuln/audit get zero CI signal** — which is how a real test failure (`settings_test.go` expecting 2 provider families vs 3 in `internal/settings/defaults.go:105`) went unnoticed until I ran it.
2. **MEDIUM — `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/settings/load.go:157`**: `Save` ends in `os.Rename(name, path)`, bypassing the Windows-tolerant `replaceFile` used everywhere else. On Windows an existing `settings.json` can hit `ERROR_ACCESS_DENIED`/`ERROR_SHARING_VIOLATION` (the settings watcher at `internal/settings/watch.go` re-opens it), so settings become unwritable — a regression the autosvc writer already solved.
3. **MEDIUM-LOW — `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/memory/memory.go:227`**: same plain `os.Rename` in its private `atomicWrite`; same Windows exposure for the crash ledger/index writes.
4. **LOW — `mediafix.go:30`**: `_pragma=journal_mode(WAL)` permanently changes the journal mode of a database this process does not own (Crush's), and leaves `-wal`/`-shm` sidecars next to it. When WAL is impossible (UNC/network share, read-only dir) the failures are swallowed silently (`mediafix.go:355-371`, `661-668`) — media fixing becomes a silent no-op with no log line.
5. **LOW — Windows ACL gap**: every `0o600`/`0o700` (files.go, load.go:142, memory.go, key file checks) is a no-op on Windows; nothing hardens the key/ledger files' NTFS ACLs, so protection relies entirely on inherited profile ACLs.
6. **LOW — `internal/autosvc/replace_windows.go:40-49`**: leaves `<target>.omega-replaced` behind if the process dies between the two renames, and the failure is unlogged; same pattern for `updater`'s `.stale` (accepted by design, but never surfaced in logs).
7. **LOW — Makefile `install`/`dist` targets**: use `install(1)` and `zip(1)`, so they are Linux/macOS-only; a Windows developer cannot build a release or install locally (only `make build`/`crossbuild` work).
8. **LOW — CI has no Windows/macOS test execution** (matrix is ubuntu-only), and every OS-specific test skips or branches on `runtime.GOOS`, so `lock_windows`, `replace_windows` (including its retry/fallback branches, which are never exercised anywhere), `zedpath_windows`, `reexec_windows`, `privilege_windows` are only ever type-checked, never run.
9. **INFO — `.pre-commit-config.yaml`**: the local `go-test-short`/`go-vet`/`go-fmt` hooks run `./...` from the repo root with `pass_filenames: false`, so they hit the same missing-`go.mod` failure as finding 1.

## (3) Expansion ideas

- Add `defaults: run: working-directory: omega` to the workflow (fixes findings 1 and 9 in one line).
- Add a `windows-latest` + `macos-latest` test job running `go test -race ./...` — the only way the Windows/macOS code paths ever execute; cheap and directly serves "works on Linux, macOS, Windows".
- Hoist temp-write → fsync → chmod → rename into one shared cross-platform `atomicReplaceFile` used by `settings.Save`, `memory.atomicWrite` and `autosvc.atomicWrite`, so Windows replace semantics land once instead of three divergent copies.
- Add file-locking tests for the Windows fallback branch by injecting the error (`replaceFile` taking an injectable renamer), so the "move destination aside" path has coverage on any host.
- Make `make dist` Go-native (reuse `internal/updater/apply.go`'s tar/zip reading as a writer) so releases can be produced on macOS/Windows dev boxes.
- Log and count when a Windows `.stale`/`.omega-replaced` fallback fires, and make the retry constants (`10` attempts / 20-30 ms) named/configurable.
- Optional hardening: restrict the key/ledger files' NTFS DACL to the current user SID on Windows, and warn when the media-fix DSN cannot enable WAL instead of failing silently.

## 33. Check cycle progress for deepinfra

*2026-12-07 18:08 UTC - unknown model*

Command: sleep 90; grep -E "deepinfra" /tmp/om-isyc/cycle.log /tmp/om-isync/cycle.log 2>/dev/null | grep -v Trace | head -8; echo "---lines---"; wc -l /tmp/om-isync/cycle.log
Completed after 1m30s

---lines---
49 /tmp/om-isync/cycle.log

## 34. akiko-audit-docs

*2026-12-07 18:44 UTC - unknown model*

Audit complete. All 15 doc files read in full and cross-checked against `internal/autosvc`, `internal/bridge`, `internal/memory`, `internal/mcp`, `internal/settings`, `internal/installer`, `internal/updater`, `cmd/`, and the Makefile/workflows.

**(1) What is perfect (verified against code)**
- `docs/user/02-quickstart.md`: defaults claim exact — `ProbingEnabled:true`, `providers.models:"free_only"`, `limits.enabled:true`, `bridge.enabled:false` (`internal/settings/defaults.go`); `config init/show/get/set/unset/validate/reset-defaults --force`, `once`, `status`, `install --dry-run/--user` all exist.
- `docs/user/05-bridge.md` endpoint table, rotation strategies (`least_used`/`round_robin`/`sticky`), eligibility pseudo-code, cooldown, `/v1/models` fields (`id/free/context_length`), bare-id resolution, auth header names, constant-time compare, upstream header stripping — all match `internal/bridge/bridge.go`/`gemini.go`.
- `docs/user/06-memory.md`: all 7 tool names + input schemas match `internal/mcp/memory_tools.go`; layout (`.omega` 0700 + `.gitignore "*"`, `progress/PROGRESS-<session>.md`, `progress/index.json`, `summaries/CP1-<session>.json`), redaction regexes, compaction defaults (20/70%/90000/5/8192/model), lossless invariant check, 256 KiB checkpoint cap — all match `internal/memory/memory.go`.
- `docs/user/04-clients.md`: Codex managed-block markers + `env_key`/`wire_api`, Hermes `providers` + `${VAR}` + `.env` seeding, Antigravity `mcpServers.omega` + `gemini-api://<bridge>/models/<family>/<model>`, merge-only/`.bak`/0600/atomic/idempotent (`backupAndWrite`), per-OS paths — all match `internal/autosvc/clients.go`.
- `docs/user/07-configuration.md`: all 16 sections, precedence, `DisallowUnknownFields`, 30 s reload, 10 min interval default — match `internal/settings`.
- `docs/user/08-install-update.md`: `OMEGA_PROBING_ENABLED=false` + 30 min timer in unit files, `update check|apply --restart|status`, `version` output format, `make dist` artifact names, `latest.json` platforms — match.
- `docs/user/09-troubleshooting.md` lock semantics (run/once/writers take the lock; config/status don't) — match `cli.go`. `docs/TRACEABILITY.md` limitations and "seven MCP tools" — correct.

**(2) Wrong / missing / misleading (file + severity)**
- HIGH — `docs/user/05-bridge.md:29-32,66` and `docs/user/09-troubleshooting.md:44`: document `?key=<token>` auth (the Gemini curl example *uses* it). `bridge.auth()` (`internal/bridge/bridge.go:222-241`) only reads `Authorization: Bearer` and `x-goog-api-key`; no query-param check exists anywhere in `internal/bridge` — the documented example returns 401. (`docs/EXPANDED-CONTEXT.md:183` repeats the claim.)
- MEDIUM — `docs/user/05-bridge.md:99`: example id `nvidia1/z-ai/glm-5.3-flash` is wrong; bridge family strips account digits (`internal/autosvc/bridgecmd.go:34`), so ids are `nvidia/<model>`, `tokenharbor/<model>`. Copy-paste yields 404 "unknown model".
- MEDIUM — `docs/user/01-overview.md:43`: lists a `windows` subcommand that does not exist in the dispatch (`internal/autosvc/cli.go:49-50`); also omits the real `feed` and `media-fix` subcommands.
- MEDIUM — `docs/user/06-memory.md:100-101`: claims a 1 MiB ledger cap; `internal/memory/memory.go` enforces only the 256 KiB checkpoint cap (line 464) — the append-only ledger has no size cap.
- MEDIUM — `docs/user/03-providers.md`: matrix covers only NVIDIA/Token Harbor, but defaults ship a third **enabled** family `DEEPINFRA` (`api.deepinfra.com/v1/openai`, `wire_api: chat`, legacy glob `deepinfra*.env`, empty `key_prefix`) — mentioned nowhere in docs/; the "add a family" example also omits real fields (`primary`, `small`, `default_max_tokens`, `bare_first_id`, `use_global_base_url`, `reasoning_effort`, `free_models_field`).
- MEDIUM-LOW — `docs/user/04-clients.md:37-39`: "All writers … honour `clients.<name>.only_if_installed`" — only the codex/hermes/antigravity writers call `clientInstalled`; `write-rc`/`write-deepai`/`write-zed` have no such check.
- LOW — stale status lines: `docs/EXPANDED-CONTEXT.md:3-4` ("no implementation started") and `docs/CONTEXT-MANAGEMENT.md:3` ("implementation queued") contradict the implemented `internal/memory`/`internal/bridge` and EXPANDED-CONTEXT's own v4 section; CONTEXT-MANAGEMENT's "six tools incl. `progress_update`", checkpoint name `CP-<session>-<n>.json`, and "search results 8 KiB" don't match the 7 implemented tools (`progress_set_goal`, `memory_instructions`), `CP1-<session>.json`, and count-based search limit (20 default/100 max).
- LOW — `docs/user/05-bridge.md:48-50`: cooldown fires on 429/403 **and 402/5xx** (`bridge.go:446`); `/healthz` is unauthenticated even with a token set (not stated).
- LOW — `docs/user/06-memory.md:85-92`: quoted `memory_instructions` block is a paraphrase of `memory.Instructions` (`memory.go:613`); ledger example omits the Plan/Files/Commands sections that exist (9 sections).
- LOW — `docs/user/01-overview.md:59-66`: paths omit the `XDG_CONFIG_HOME`/`XDG_STATE_HOME` overrides honored in `settings.DefaultsFor`/`settings.Path`.
- LOW — `docs/user/08-install-update.md:40,51-62`: `.github/workflows/release.yml` lives in the parent repo root (omega/ has no `.github`), and real `latest.json` carries an extra `built_by` field.

**(3) Content to add**
1. Fix or implement `?key=` in `bridge.auth()`; until then remove it from 05/09/EXPANDED-CONTEXT and note `/healthz` is open.
2. Correct bridge model-id examples to `nvidia/<model>`; consider documenting the account-level vs family-level id distinction (`crush` uses `tokenharbor5/...`, bridge uses `tokenharbor/...`).
3. Replace `windows` with the real subcommands (`feed` — model feed server on :8090; `media-fix`) in 01-overview.
4. Add a DEEPINFRA section to 03-providers (env var `DEEPINFRA_AGENT_N`, base URL, no key prefix) and list all `families[]` fields.
5. Either implement the 1 MiB ledger cap in `internal/memory` or delete the claim in 06-memory; document search limit semantics.
6. Update the status headers of EXPANDED-CONTEXT.md / CONTEXT-MANAGEMENT.md to "implemented (internal/memory, internal/bridge)" and sync tool names, checkpoint naming, and search caps.
7. Scope the `only_if_installed` sentence to codex/hermes/antigravity; note that the Antigravity MCP entry also gets `env: {OMEGA_SETTINGS_FILE: …}` and that `gemini_base_url` is required for the CLI `customModelsConfig`.
8. List valid `progress_read`/`progress_append` section names (goal, plan, decisions, facts, questions, files, commands, errors, checkpoints) in 06-memory; add the XDG note to 01-overview's locations table.

## Session 2 — client-writers

# Client Integration Writer Audit — omega `internal/autosvc`

**Files present:** `clients.go` (Codex+Hermes+Antigravity writers), `deepai.go` (pi/deepai-code), `zed.go`, allowlist writer in `service.go`. **Not present:** `crushrc.go`, `codex.go`, `hermes.go`, `antigravity.go`, `pi.go` (task's names). No Go code writes `crushrc` — it is hand-maintained and sources the generated `*-models.rc` allowlists. Targets `~/.codex`, `~/.hermes`, `~/.gemini` don't exist on this machine, so those writers are unexercised here; findings for them are code-level.

---

## HIGH

**H1. No pruning of dead/removed accounts in the merge-only writers** — `deepai.go:46` ("never removes foreign providers", but it never removes *its own* stale ones either), `clients.go:148-196` (Hermes merges into `doc["providers"]`, old keys survive), `clients.go:200-271` (Antigravity `servers["omega"]` merge + `customModels` rebuilt but stale provider blocks persist across account removals). Only Codex prunes (`clients.go:51-80` regenerates the whole delimited block). If an account is removed from `~/.zshrc`, `nvidia3` etc. remain in `models.json`, `auth.json`, and Zed forever with a dead key, and every client keeps offering its models.
**Fix:** in each writer, build the managed-ID set (`providers[p.ID]` loop) and delete any existing key under the writer's ownership (e.g. track managed IDs in `models-store.json`/state, or derive "managed" as `cfg` family prefixes: `nvidia<i>`/`tokenharbor<i>`) before merge. Also replace the hard errors at `deepai.go:97` / `zed.go:122` (`refusing to write an empty …`) with "clear managed section and write", so the last-account-removed case doesn't strand stale config forever.

**H2. Zed: 10 stale duplicate provider blocks + secret duplicated 20×** — `~/.config/zed/settings.json:789-1034` contains flat `language_models.tokenharbor…tokenharbor5` blocks (silently ignored per `zed.go:8-10`'s own comment), leftover from an older writer; the real ones are `openai_compatible` at lines 1035-1260. The writer preserves them forever ("preserved byte for byte", `zed.go:11-12`). Each managed block stores the literal key twice — `api_key` and `custom_headers.Authorization` (`zed.go:117-121`; confirmed identical in live file) — i.e. **20 literal secret copies** in one file; rotating half of them desyncs.
**Fix:** in `WriteZedSettings`, after parsing `languageModels`, `delete(languageModels, id)` for managed IDs (`nvidiaN`, `tokenharborN`) not under `openai_compatible`; drop `custom_headers` (Zed sends `api_key` as Bearer itself).

**H3. Hermes env seeding never updates rotated keys and can be blocked by comments** — `clients.go:186-193`: `if strings.Contains(env, name+"=") { continue }`. Any pre-existing line — including `# NVIDIA_AGENT_1=oldkey` — permanently blocks updating that var; a rotated key in `~/.hermes/.env` is served stale while `config.yaml` still references `${VAR}`. No quoting: a value containing `"`/`#`/${} corrupts the dotenv.
**Fix:** parse `.env` lines, replace the line for a matching var name (uncommented or commented), and write `name+"="+strconv.Quote(value)`, preserving all other lines.

## MED

**M1. Antigravity settings path derived from MCP path** — `clients.go:243-245`: `settingsPath := filepath.Join(filepath.Dir(filepath.Dir(target.Path)), "antigravity-cli", "settings.json")`. `target.Path` is user-configurable (`settings.go:127`); pointing it at e.g. `~/.config/antigravity/mcp_config.json` silently relocates the CLI settings to `~/.config/antigravity/antigravity-cli/settings.json`, and leaves the previous `modelProvider`/`customModelsConfig` behind un-reverted. Defaults hardcode `~/.gemini/config/mcp_config.json` (`defaults.go:181-183`), unverifiable on this machine.
**Fix:** add an explicit `AntigravityTarget.SettingsPath` setting (default `~/.gemini/antigravity-cli/settings.json`) and, when `GeminiBaseURL` is empty, remove your previously written `modelProvider`/`customModelsConfig` keys (track with a marker key) instead of leaving a dead bridge config.

**M2. Non-atomic two-file pairs (credentials can lag config)** — `deepai.go:141` writes `models.json` then `deepai.go:158` writes `auth.json`; a failure/crash between the leaves new providers listed but unconfigured (pi gates availability on `auth.json`, per the comment at `deepai.go:69-72`). Same shape in Hermes: `config.yaml` written (`clients.go:178`) before `.env` (`clients.go:195`).
**Fix:** write `auth.json`/`.env` **first** (credentials-only merge is safe before list update), then the model file; or stage both temp files and rename back-to-back.

**M3. Hermes YAML map ordering is nondeterministic → rewrite churn every tick** — `clients.go:159-178` decodes into `map[string]any` and re-marshals; `yaml.v3` emits `map[string]any` keys in Go map-iteration order, so the file changes on nearly every run → `backupAndWrite` rewrites + rotates `.bak` needlessly (runs every reload tick, `cli.go:468/482`). Same risk is absent in deepai/zed because they marshal sorted `map[string]json.RawMessage`.
**Fix:** decode providers into a stable structure or sort keys before marshal (custom `yaml.Marshaler` or rebuild via ordered node tree).

**M4. Go `%q` is not TOML** — `clients.go:66-70` emits `name = %q`, `base_url = %q`, `wire_api = %q`, `env_key = %q`. Go quoting can produce `\a`, `\v`, `\xNN` escapes (invalid in TOML basic strings) for names/URLs containing control bytes; codex then fails to parse the whole config.
**Fix:** validate the strings (`baseURL`, `provider.Name`, `wire`) against `^[ -~]+$`-ish safe set or escape manually with TOML rules before `fmt.Fprintf`.

**M5. Antigravity lists every model once per account** — `clients.go:253-262`: `family := provider.ID` and the loop appends entries for **every** provider, so with 5 NVIDIA accounts the CLI gets 5×16 identical models named `gemini-api://…/models/nvidia1/<id>` … `nvidia5/<id>`. Route variety is the bridge's job, not the client's model list.
**Fix:** collect entries into `map[familyKey]` keyed by model ID (first account wins) or dedupe by `entry.ID` across accounts of the same family before appending.

## LOW

**L1. `clientInstalled` treats any existing parent dir as "installed"** — `clients.go:35-43`: `~/.codex` created by anything else triggers writing into it. Fix: require the binary (exec.LookPath) or the exact file/classic config.

**L2. Antigravity config parsed without JSONC stripping** — `clients.go:214` uses plain `json.Unmarshal` while `zed.go:127-158` proves users' files carry comments; a commented `mcp_config.json` aborts the write. Fix: reuse `stripJSONComments` (move to a shared file).

**L3. `backupAndWrite` clobbers the single `.bak` before the atomic write** — `clients.go:47-48`: a half-corrupt new write leaves only the old `.bak`, and repeated failures overwrite the last good backup. Fix: keep `.bak`, `.bak.1` or write `.bak` only after successful atomic write (swap-backed).

**L4. crushrc env fallback `eval` on rc-file lines** — `~/.config/crush/crushrc:16-19`: `eval "$(grep …)"` executes whole `export VAR=value; <anything>` lines; only `$( ` and backticks are filtered, so `VAR=x; cmd` survives. Fix: source via a restricted parser (`grep -E … | while IFS== read -r k v; do export "$k=$v"; done`) or have the Go env parser (`env.go:290`) emit a temp file.

**L5. Stale Coarena artifacts** — `coarena1..4-models.rc` (24 models each) exist under `~/.config/crush/` but the family is absent from settings (`defaults.go:85-91`) and `coarena.env` doesn't exist, so `crushrc:45-56` never sources them. Harmless now, but they'll be silently revived if someone adds `coarena.env` with a stale 24-model list. Fix: delete the orphan `.rc` files (writer-side: have `write-rc` warn about `*-models.rc` files whose provider ID isn't in `cfg.Providers`).

## Verified-healthy

- Keys in `auth.json`, Zed, and `~/.zshrc` (`NVIDIA/TOKENHARBOR_AGENT_1..5`) all match — no rotated/stale literals (checked pairwise).
- `models.json`: 5×16 + 5×4 models, no duplicates, `$VAR` apiKey refs with literals confined to `auth.json` (`deepai.go:69-94`) — by design, mode 0600 verified.
- Codex writer prunes correctly and isn't active (`~/.codex` absent).
- All file permissions 0600; writes are atomic (`files.go:31`) under a lock (`lock_unix.go`).

## Session 2 — bridge-http

# Bridge HTTP Audit — `internal/bridge`

`go test -race ./internal/bridge` → **ok** (1.03s), but tests are single-goroutine, so races are latent, not proven absent.

## 1. SSE / streaming — HIGH

- **No flush on OpenAI SSE passthrough.** `bridge.go:306-308` does `copyHeaders` → `io.Copy(w, resp.Body)`. Go's `http.Server` buffers ~4KB, so `stream:true` chat completions stall until the buffer fills or the handler returns. `payload.Stream` is parsed (`bridge.go:283`) and then ignored.
  **Fix:** in `handleChat`, if `payload.Stream` (or upstream `Content-Type: text/event-stream`), set `X-Accel-Buffering: no` and copy through a flushing writer: `flusher, _ := w.(http.Flusher)` + `io.CopyBuffer` with a `flushWriter{flusher}` that calls `Flush()` after each `Write`.
- **Gemini SSE is flushed but not error-aware.** `gemini.go:351-411` flushes per event (`:398`) but on upstream error mid-stream it just `return`s (`gemini.go:407`) — client sees a truncated stream, no `error` event. Only `data: ` (with space) is parsed (`gemini.go:358`); `data:{...}` is silently dropped.
  **Fix:** accept `strings.TrimPrefix` on `"data:"` after trimming the space; on `err != nil && err != io.EOF` emit `data: {"error":{"code":502,"status":"UNAVAILABLE"}}`.
- **No upstream timeout.** `bridge.go:127-133` sets no `Timeout` and the transport has no `ResponseHeaderTimeout`; a hung provider pins a request forever (`ReadHeaderTimeout`/`IdleTimeout` at `bridge.go:493-495` don't cover it).
  **Fix:** `Transport{ResponseHeaderTimeout: 30*time.Second}`; wrap non-stream forwards with `context.WithTimeout(ctx, 120*time.Second)`; leave streaming without a total deadline.
- **Client disconnect** does propagate (`r.Context()` → `forward`, `bridge.go:374`), so upstream is cancelled — acceptable. **bufio reuse:** `bufio.NewReader` per call (`gemini.go:353`) is fine, no shared buffer bug.
- **Chat body silently truncated instead of 413.** `bridge.go:276` uses `io.LimitReader(32<<20)`; a 40MB body is cut and surfaces as `400 model is required` (`bridge.go:285`), unlike the Gemini path which correctly 413s (`gemini.go:107-111`).
  **Fix:** use `readLimitedBody(r.Body, 32<<20)` and return 413.

## 2. Auth — MED

- `?key=` accepted (`bridge.go:236`) → token in URL → leaks into proxy/access logs, browser history. Keep for Gemini compat but redact (`r.URL.Query()` never logged) and prefer header; **LOW** risk but note it.
- **Auth fully disabled when `AuthToken == ""`** (`bridge.go:224`) — an unset `bridge.auth_token` exposes all models/keys to the network. **Fix:** fail closed unless `cfg.AllowAnonymous`, else log a warning at `Run` (`bridge.go:487`).
- Compare is constant-time and length-safe (sha256 + `subtle.ConstantTimeCompare`, `bridge.go:238`, `bridge.go:186-189`) — **good**.
- **Precedence bug:** a stale `Authorization: Bearer x` wins over a valid `x-goog-api-key` (`bridge.go:229-237`) → Gemini clients carrying both get 401. **Fix:** try all sources, accept if any matches.
- **Leakage:** upstream error bodies are echoed verbatim to clients (`gemini.go:138-139`, `gemini.go:182`) — may expose provider/account detail. `/healthz` is unauthenticated (`bridge.go:218`) and reveals model count (LOW).
- Credential stripping upstream is correct (`bridge.go:341-351`); `copyHeaders` skips Content-Length/Transfer-Encoding (`bridge.go:353-362`).

## 3. Routing — HIGH

- **No failover on 5xx/402.** `forward` rotates only on 429/403 (`bridge.go:387`), though `rateLimitedStatus` (`bridge.go:181-186`) treats 402 and ≥500 as limit-worthy. A 500 is returned to the client with no retry, despite `noteFailure` benching the account (`bridge.go:304`).
  **Fix:** rotate on `rateLimitedStatus(resp.StatusCode)`; keep 4xx (400/404) non-rotating.
- **`Retry-After` is always dropped.** `bridge.go:398-402` sets `&LimitExhausted{RetryAfter: 0}`, so `gemini.go:126-127` never emits the header, and the OpenAI path answers 503 with no hint (`bridge.go:297`).
  **Fix:** carry the max `retryAfterFrom(resp)` seen into `LimitExhausted.RetryAfter`; in `handleChat` return 429 + `Retry-After` when `*LimitExhausted`.
- **Round-robin is global, not per-model.** `bridge.go:449` uses `s.rrIndex[""]` — one counter for all families/models, contradicting "rotates accounts per model" (`bridge.go:274`).
  **Fix:** key by `family+"/"+model`.
- **Policy not enforced at request time.** `eligible()` allows paid models whenever the account is on-plan (`bridge.go:431`) regardless of `cfg.ModelsPolicy`; only the catalog filter honors it (`catalog.go:99`).
  **Fix:** in `eligible`, for `!free` also require `strings.EqualFold(s.cfg.ModelsPolicy, "all")`.
- **Free-model allowlist mismatch with `autosvc.CanServe`.** Bridge applies `state.FreeModels` even when `ModelsEnabledKnown` is false (`bridge.go:428`); autosvc requires `ModelsEnabledKnown` (`internal/autosvc/tier.go:64`). Bridge uses `containsModel` (`bridge.go:201-208`) vs autosvc's exact-match loop (`tier.go:65-69`) — different semantics.
  **Fix:** mirror `CanServe` exactly; drop the `!=`/`":free"` fuzzy matching or make autosvc use the same helper.
- `sticky` rotation never rotates (`bridge.go:453-454`) — LOW/MED; implement per-model affinity or drop the mode.

## 4. Catalog — HIGH

- **Fetch failure wipes the account's models.** `catalog.go:84-88` `continue`s on error, then `catalog.go:128-131` replaces the whole catalog → a single upstream 500 empties `/v1/models` and makes every request 404. `RefreshCatalog` always returns `nil` (`catalog.go:133`), so callers can't detect it.
  **Fix:** keep last-known entries per family/account and merge on failure; return an error if *all* accounts failed; log per-account failures (already logged at `catalog.go:86`).
- **`models_enabled` gating missing in the catalog.** `RefreshCatalog` checks only FreeExhausted/OnPlan/policy/limits (`catalog.go:94-108`), never `ModelsEnabled`/`ModelsEnabledKnown`/`FreeModels` — but `eligible()` does (`bridge.go:425-429`). Result: `/v1/models` advertises models that can never be served → 503 on an advertised model.
  **Fix:** apply the same `CanServe` predicate in `RefreshCatalog`.
- **Bare-id collisions.** `resolve` claims "Bare ids are accepted when unambiguous" (`bridge.go:317`) but returns the first match with no ambiguity check (`bridge.go:318-322`); catalog is sorted by family-qualified ID (`catalog.go:123`), so the winner is arbitrary (`nvidia/x` vs `tokenharbor/x`).
  **Fix:** collect matches; if >1, return 400/404 "ambiguous model id" (or require the family-qualified id).
- **Shapes:** `/v1/models` is OpenAI-ish with non-standard `free`/`context_length` and `created:0` (`bridge.go:264-271`) — acceptable but document it. `/v1/limits` returns `{"accounts":[{provider,tier,limit_kind,limit_until,exhausted}]}` (`bridge.go:466-486`) and **omits model-level limits** and the free/plan distinction (MCP returns a *different* shape: `on_plan`, `free_exhausted`, `plan_exhausted`, `mcp.go:118-127`) → two divergent contracts.
  **Fix:** one shared struct for HTTP+MCP, include `models` limits and `on_plan`/`plan_exhausted`/`free_exhausted`.
- **Disk reads per request.** `eligible()` calls `loadAccountState` (`bridge.go:420` → `catalog.go:22`) and `loadModelState` (`bridge.go:437` → `catalog.go:35`) for **every candidate account on every request** → 2+ file reads per request; `/v1/limits` (`bridge.go:474`) and MCP `limits_status` (`mcp.go:119`) do more.
  **Fix:** cache state with a 1–2s TTL (or stat-mtime check) in a `sync.Map`; daemon writes atomically, so stale reads are safe.
- Gemini `name` embeds a slash (`gemini.go:57`, `gemini.go:96` → `models/tokenharbor/x:free`) — non-standard Gemini model names (MED).

## 5. Concurrency — MED

- `modelCooldowns` is a **package-level global** (`bridge.go:64`) shared by every `Server` in-process and never pruned → cross-instance interference + unbounded growth.
  **Fix:** move to a `*Server` field and delete expired entries on write.
- `s.cfg.ModelsPolicy` is read without a lock (`catalog.go:99`) and mutated in tests (`bridge_test.go:301`) → real race if config is ever reloaded.
- `noteSuccess`/`noteFailure` (`bridge.go:463-495`) walk `s.accounts` with no lock — safe only because the map is write-once in `New` (`bridge.go:141`); add `RLock` for safety.
- `handleLimits` (`bridge.go:466`) and `mcpLimits` (`mcp.go:118`) iterate `s.accounts` unlocked — same caveat.
- No `sync.Pool`/`bufio` reuse issue; `rrIndex` is properly locked (`bridge.go:448`).

## 6. Test gaps that hide all of the above — HIGH

No test exists for: `streamGemini` (zero SSE coverage), `handleChat` streaming/flush, auth via `?key=`/`x-goog-api-key`/precedence, failover on 5xx, `Retry-After` propagation, `LimitExhausted.RetryAfter`, catalog fetch-failure retention, `models_enabled=false` gating, bare-id ambiguity, Gemini `GET /v1beta/models/{id}` with a colon id, `/v1/models` and `/v1/limits` shapes, per-model round-robin, and **any concurrent request** (so `-race` proves nothing).
**Fix:** add table tests for each bullet above; a parallel-request test (e.g. 50 goroutines × 2 accounts) plus `-race`; a `httptest` SSE server emitting `data: ` chunks with delays and a flush-assertion (`w.(http.Flusher)` check) to lock in the flush fix.

**Top 5 to fix first:** SSE flush (`bridge.go:308`), 5xx failover + `Retry-After` (`bridge.go:387`, `398`), catalog retention on fetch failure (`catalog.go:85`), `models_enabled` gating parity (`catalog.go:94` vs `tier.go:56`), per-request state caching (`bridge.go:420`).

## Session 2 — settings-updater-ci

## Audit: settings/config, config CLI, updater, installer, CI, doc claims
Repo: `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER` (Go module lives in `omega/`; CI + pre-commit live one level up).

### 1. Secret leakage in config show/get — HIGH
- `internal/autosvc/configcmd.go:51-61` (`show`) prints the whole effective `Settings` as JSON; `configcmd.go:80-103` (`get`) prints any single value. The settings structs carry secrets in plain JSON tags: `internal/settings/settings.go:187` (bridge.auth_token), `:279` (providers.accounts map of raw keys), `:327` (feed.auth_token), `:358` (database.password), `:367-368` (storage access/secret key), `:375` (nvidia.api_key).
- Verified leak: `HOME=$T XDG_CONFIG_HOME=$T OMEGA_MODEL_FEED_AUTH_TOKEN=SUPERSECRET go run ./cmd/auto-services config show` → `"auth_token": "SUPERSECRET"`. `config get feed.auth_token` leaks the same.
- Fix: add `internal/settings/redact.go` with `func (s Settings) Redacted() Settings` (mask `Feed.AuthToken`, `Bridge.AuthToken`, `Database.Password`, `Storage.AccessKey/SecretKey`, `NVIDIA.APIKey`, every value of `Providers.Accounts` → `"***"`), use it in `configcmd.go:56` and `:98`; add `config show --raw` (explicit opt-in) for scripts. AGENTS.md "Keys: never logged, `json:\"-\"` in structs" is false for settings structs.

### 2. config semantics
- **Unset materializes the default instead of removing the key — MED.** `configcmd.go:109-138`: the doc is built from `readFileSettings` (defaults **+** file, `configcmd.go:153-174`), `documentUnset` (`configcmd.go:269-296`) deletes the key, `fromDocument` (`configcmd.go:190-201`) re-decodes over `settings.Defaults(...)` → the key returns as the default value and `settings.Save` writes it explicitly. Verified: after `set interval 5m` + `unset autoservices.interval`, the file contains `"interval": "10m0s"`. Consequence: every `set`/`unset` rewrites the file with **all** defaults, so future default changes never reach the user, and `unset` of a non-existent key silently succeeds (`configcmd.go:277` `delete` ignores absence). Fix: keep the file as an overlay — read the raw file into `map[string]any` (no defaults), delete/set there, and validate by decoding onto `settings.DefaultsFor(home, lookup)`; write only the overlay.
- **XDG default divergence CLI vs daemon — HIGH.** `configcmd.go:126` and `:160` use `settings.Defaults(home)` (ignores `XDG_CONFIG_HOME`), while the daemon/API use `settings.DefaultsFor(home, lookup)` (`internal/settings/load.go:27`, `internal/settings/defaults.go:21`). Verified with `XDG_CONFIG_HOME=$T/cfg`: after one `config set`, the file pins `config_dir: $HOME/.config/crush` and `state_dir: $HOME/.local/state/...`, so the daemon now writes outside XDG even though `settings.Path()` (`internal/settings/settings.go:401-415`) is XDG-aware. Fix: `configcmd.go:126,160` → `settings.DefaultsFor(settingsHome(lookup), lookup)`.
- **Live reload gaps — MED.** `internal/autosvc/cli.go:438-468` applies interval/limit/media/bridge/client writers but never calls `buildLogger` (only at startup, `cli.go:60`) → `logging.level`/`logging.output` are **not** live (AGENTS.md claims they are). `internal/config/config.go:101-113` loads once; `cmd/api`, `cmd/worker`, `cmd/media-mcp` and the feed server never watch the file → no reload there. Fix: in the reload branch call `logger = buildLogger(currentCfg, logger)` and re-assign the local logger; document that api/worker are start-only.
- **tier_url https — mostly OK.** `internal/settings/validate.go:77-79` enforces https (localhost exempt) and `internal/autosvc/tier.go:127` fetches it; residual gap: the tier host is unconstrained (a `tier_url` on a third-party host receives the account key). Fix: require `tier_url` host == family `base_url` host, or an explicit `allow_cross_host_tier`.

### 3. Windows-unsafe writes — MED/HIGH
- `internal/settings/load.go:157` — `settings.Save` ends in `os.Rename(name, path)`; on Windows this fails with ERROR_SHARING_VIOLATION/ACCESS_DENIED when the destination is open (the exact case `internal/autosvc/replace_windows.go:131-162` exists for) → `config set` fails while the daemon watches the file.
- `internal/memory/memory.go:247` — same `os.Rename` in `atomicWrite`.
- Other non-atomic writes: `internal/installer/installer.go:104` (unit files), `internal/updater/apply.go:125` (`.previous` snapshot), `internal/autosvc/clients.go:69` (`.bak`).
- Fix: export the existing helper (`internal/autosvc/replaceFile`) into a shared package (e.g. `internal/fsx`) and use it in `internal/settings/load.go:157`, `internal/memory/memory.go:247`, `internal/updater/apply.go:125`.

### 4. Updater / installer
- **No signature, only sha256 from the same unsigned manifest — HIGH.** `internal/updater/apply.go:285-290` verifies the archive against `artifact.SHA256` delivered by the same manifest → no authenticity. Fix: sign `latest.json` (minisign/cosign) and verify before use; pin the release key.
- **HTTPS not enforced on the manifest fetch — MED.** `internal/updater/manifest.go:93-113` accepts any scheme (only `apply.go:262` checks the artifact URL). Fix: reject non-https in `FetchManifest` (allow 127.0.0.1 for tests).
- **GitHub asset-base logic — MED.** `internal/updater/manifest.go:35-54` derives the archive base from the `latest.json` asset dir (correct for the API path), but the documented manifest URL `…/releases/latest/download/latest.json` (AGENTS.md) resolves archives to `…/releases/latest/download/<name>` (`apply.go:330-339`) while assets live in `…/releases/download/v1.0.0/` → 404. Fix: emit `"url"` per artifact in `cmd/release-manifest/main.go:69-74` (absolute releases URL) or resolve against the release tag.
- **No rollback on partial install — MED.** `apply.go:322-325` snapshots then replaces; if `replaceFile` fails the new image is gone and `.previous` is ignored; `internal/installer/installer.go:88-118` writes unit files then runs commands and aborts on the first error with no undo. Fix: restore `.previous` when replacement fails; make installer steps transactional (record written paths, unlink on failure).
- **Windows re-exec — LOW/MED.** `internal/updater/reexec_windows.go:14-25` starts a child then `os.Exit(0)`; the running image was renamed to `.stale` and `os.Remove(stale)` (`internal/updater/replace_windows.go:37`) fails silently on a locked exe → `.stale` accumulates; the child may race the daemon lock. Fix: keep `.stale` cleanup in the next start-up and wait for the lock to be free.
- **launchd logs — MED.** `internal/installer/plan_darwin.go:263-264` writes to `/var/log/<name>.log`; a user LaunchAgent cannot write there → launchd logs vanish. Fix: `~/Library/Logs/<name>.log` for `--user`.
- **`--user` ignored on Windows — LOW.** `internal/installer/plan_windows.go:343` always plans a system install (`NeedsRoot: true`) while the CLI advertises `--user`.

### 5. CI / Makefile / pre-commit — HIGH
- The module is `omega/`, CI is at the repo root: `.github/workflows/ci.yml` jobs `lint` (27), `vuln` (45), `test` (88, 95), `build` (132, 134), `audit` (146, 150) have **no `working-directory: omega`** → no `go.mod` at the root → all fail. Only `crossbuild` (113-116) and `release.yml` (177-184) set it.
- `ci.yml:95` integration test path `./tests/` is wrong (module is `omega/tests/`, tagged `//go:build integration`).
- `ci.yml:31` `gofumpt -l -d omega/ .github/workflows/` points gofumpt at YAML and skips the root; `gofumpt` needs `omega/` only, and `-d` alone never fails the job.
- No Windows/macOS runner matrix: only `make crossbuild` compiles; AGENTS.md claims the suite is green on Windows runners — unverified in CI.
- `.pre-commit-config.yaml:215,222,229,236` run `go fmt/vet/test/gofumpt ./...` from the **repo root** (no go.mod) → all fail; `detect-secrets` baseline `.secrets.baseline` is missing. Fix: prefix every `entry` with `cd omega &&`, add `working-directory: omega` to the Go hooks, add the baseline file or drop the arg, add `windows-latest`/`macos-latest` jobs running `go test ./omega/...`.
- `Makefile:41-45` uses `install(1)` (not on Windows), `:77` `zip(1)` (absent on macOS), `:48` `rm -rf`; `Makefile:15` `go fmt` ≠ CI gofumpt (format drift). Fix: `mkdir -p`+`cp`+`chmod` instead of `install`; `python3 -m zipfile`/bsdtar; add a `gofumpt` target and use it in `make all`.

### 6. Doc claims the code does not do
- AGENTS.md "atomic writes go through `replaceFile` … which `os.Rename` alone cannot survive" — false for `internal/settings/load.go:157` and `internal/memory/memory.go:247`.
- AGENTS.md "the log level/destination are all live" — false (`internal/autosvc/cli.go:60` only).
- AGENTS.md "`config unset <key>` remove a key from the file so the default applies again" — it re-materializes the default (§2).
- AGENTS.md "Keys: never logged, `json:\"-\"` in structs" — false for the settings tree (§1).
- AGENTS.md "`.github/workflows/release.yml` builds and attaches it on every `v*` tag" — the file exists but lives outside the module and its artifact glob omits nothing critical; however the updater's documented `releases/latest/download` URL does not match the published layout (§4).
- AGENTS.md "REST API binds to `127.0.0.1` by default" / "`DB_SSL_MODE=require` and `STORAGE_USE_SSL=true` by default" — true only with a settings file; the env-only path in `internal/config/config.go:117,128,138` defaults to `0.0.0.0`, `disable`, `false`.
- AGENTS.md "CI crossbuild job" / "the suite is green on Windows runners" — no such CI jobs exist.

## Session 2 — prompt-traceability

I have enough evidence. Compiling the traceability audit now.

# Instruction→Implementation Traceability Audit (`omega/`)

Sources: 130 prompts in /tmp/prompts.txt vs code (internal/autosvc, bridge, memory, mcp, settings, updater, installer) and docs/. **Verification note: `go test ./internal/autosvc` FAILS — 5 client-writer tests red (clients_test.go:75 codex idempotency; hermes/zed/deepai writers). All other packages pass.** Config-show redaction / unset semantics are owned by a peer audit; not duplicated below.

## A. Provider/account config quality
- Same config shape for all providers, per-account (nvidia1-5, th1-5): **implemented** — family-driven writers; `Provider` struct internal/autosvc/config.go:22-77; defaults internal/settings/defaults.go:100-144.
- Only image-capable models get image attachments: **implemented** — media probes (image/audio/video) with conclusive verdicts override name heuristic, internal/autosvc/state.go:483-491 (resolveMedia), probe.go:542-640; allowlist emits `--supports-images` only when supported, state.go:604-611.
- No models outside free endpoints loaded: **implemented** — `FreeOnly` gate + `catalogEntry.isFree` (zero pricing), probe.go:252-260; plan.go:51 filters `:free`/paid.
- Duplicate models: **implemented** — state keyed by map id, plan dedups (plan.go:52), `validateRC` fails on duplicate "model add" lines, state.go:754-756.
- Image-enabled models that don't advertise: **partial** — NVIDIA /v1/models exposes no capability metadata; name heuristic is intentionally conservative (state.go:668-683), inconclusive probes leave support unknown → may stay disabled.
- Unique env names `<FAMILY>_AGENT_<N>`: **implemented** — discovery internal/autosvc/env.go:53-111; writer-time validation clients.go:33-52; shell-rc fallback (~/.zshrc) env.go:243-290.
- Broken/wrong key edge cases: **implemented** — key-prefix validation env.go:113-132, `Warnings` surfaced in status (config.go:174-178, status.go).
- Per-key rotation till limit: **implemented (bridge/feed)** — account rotation on 429/403/402/5xx, bridge.go:365-405, least_used/round_robin/sticky bridge.go:445-460; feed KeyPool round-robin+health internal/feed/keypool.go:111-113. Not in native Crush path (see gap 6).
- Free/pro detection: **implemented** — tier probe per family internal/autosvc/tier.go:122-198; `CanServe` gating tier.go:56-75; `models` policy free_only|all defaults.go:104; "(Free)" labels state.go:592-596; `:free` suffix defaults.go:127.

## B. Client support & MCP fallback
- Crush: **implemented** — allowlists `<id>-models.rc` written by service.go:267/384/550 + validated state.go:727-756; `~/.config/crush/crushrc` sources them (verified on disk: `source "$HOME/.config/crush/nvidia$i-models.rc"`), request-timeout 1500s = **25 min gateway implemented** (crushrc, user file).
- pi/deepai-code: **implemented** — models.json w/ contextWindow, thinkingLevelMap, image input; `$VAR` refs in models.json, literal in auth.json; internal/autosvc/deepai.go:67-189, 204-229.
- Zed: **implemented** — nested `language_models.openai_compatible`, context_window/max_output/supports_images/thinking, internal/autosvc/zed.go:30-120.
- Codex CLI: **implemented** — `[model_providers.*]` delimited block, wire_api per family, env_key; clients.go:80-140; research docs/CLIENT-SUPPORT-RESEARCH.md.
- Hermes CLI: **implemented** — providers dict + `.env` literal credential seeding, clients.go:142-214.
- Antigravity: **partial** — App/IDE: MCP-only (`mcp_config.json`), clients.go:219-290; CLI needs user-exported `GOOGLE_GEMINI_BASE_URL` (docs/user/04-clients.md:33-35; honest limitation docs/TRACEABILITY.md:31-33).
- Claude Code (prompts 4272/4311/4339): **missing** — no writer, no doc mention anywhere (grep: only model-name fixtures; docs/user/04-clients.md matrix has no Claude Code row).
- Coarena prep (prompt 7714): **missing in repo** — zero code/doc mention; only a stale user-level coarena.env crushrc reference.
- MCP bridge fallback + toggle: **implemented** — internal/bridge (OpenAI chat/Responses + Gemini + MCP, auth constant-time bridge.go:222-243), `bridge.enabled` default false defaults.go:219; memory tools registered bridge/mcp.go:20-34.
- deepai.org provider (10123/10307/11147): **missing** — user later deferred ("just leave the deepai", 11179); five UUID keys structured for `<FAMILY>_AGENT_<N>` discovery but no family defined.

## C. Realtime service
- Always running, self-locking: **implemented** — daemon loop cli.go:357-410, flock lock_unix/windows, `install` plans.
- Limit/error detection + auto config update + monitor till lifted: **implemented** — probe 429/402/503→`SetModelLimit` probe.go:111-124, recordProbeLimits service.go:646-658; `RunLimitRecheck` re-probes limited models/accounts every `limits.monitor_interval` (5m) forever service.go:657-716; after change, allowlist + pi/Zed/Codex/Hermes/Antigravity rewritten cli.go:481-482.
- Auto key switching on limit: **implemented in bridge** (per-account cooldown + eligibility bridge.go:407-442); daemon also benches accounts tier.go:36-37.
- 60s media fix across ALL Crush projects: **implemented** — 60s ticker (defaults.go:106-110), full-home `findCrushDBs` walk incl. project `.crush`, cached 60s mediafix.go:373-453, 519-559; strips base64 keeping most-recent `keep=1` at threshold 2, mediafix.go:56-131; 422 triggers scrub service.go runMediaFix.
- Low memory: **implemented (mostly)** — slot-limited probes service.go:40-46, capped reads files.go:71-86, discovery cache, no watchers. No `debug.SetMemoryLimit` guard (prompt 6976) — build OOM risk remains external.
- Timeout monitoring + "continue" prompting: **removed per user instruction** (6261/6879) — correctly absent; config.go:88-91 documents media-fix-only when probing disabled.

## D. Context
- Hidden per-session PROGRESS.md owned by MCP: **implemented** — internal/memory/memory.go:1-9, 144-149, `.omega/progress/PROGRESS-<session>.md` 0600; redaction patterns memory.go:77-80.
- Compaction after N requests, nothing lost: **implemented** — checkpoints + digest + loss-verification memory.go:481-571; defaults AfterTurns=20/bar 90k (defaults.go:213-220); 7 MCP tools mcp/memory_tools.go:36-77; `context_status` reports due-ness.
- Correct context windows: **implemented** — Crush `--context-window` from verified map state.go:693-721 + probed catalog (state.go:286); Zed/bridge/deepai pass context through (zed.go:33-36, deepai.go:39, bridge/catalog.go:51).
- Max thinking per model: **implemented** — `--thinking always` for toggleable, else `--reasoning-effort max`; FreeOnly families get no flag to avoid gateway rejects, state.go:577-600; client limitation documented (TRACEABILITY.md:35-36).
- Crush "don't trim oldest, compaction only": **implemented** — no trimming logic; only compaction + allowlist suppression.

## E. Config system
- Runtime knobs/defaults/regenerate/live refresh/secret safety: **implemented** — settings.go full schema; `config init/get/set/unset/validate/reset-defaults` configcmd.go:15-68; `NewWatcher` poll-reload, invalid edits rejected watch.go:36-65, wired in daemon cli.go:395-419; keys never live in settings.json (only env/keyfile). `config show` redaction/unset semantics: peer audit covers.

## F. Production delivery
- Cross-platform: **implemented** — Makefile crossbuild+dist+latest.json (Makefile:54-82), build-tagged lock/replace (lock_*/replace_*), zedpath_*, modernc sqlite; 6 OS/arch per docs.
- Admin install: **implemented** — installer.go plans + systemd/launchd/sc.exe+ schtasks (plan_linux/darwin/windows.go), `NeedsRoot`, privilege checks privilege_*.go, dry-run installer.go:48-58.
- Auto-update via JSON manifest without interruption: **implemented** — manifest.go (also GitHub-latest API shape), sha256 required unless disabled apply.go:25-45, atomic replace + reexec reexec_*.go; daemon ticker cli.go:405-416.
- Docs: **implemented** — docs/user 01-09 + TRACEABILITY + IMPLEMENTATION-LOG + research dossier.

## Top 12 gaps by user impact
1. **Claude Code support missing** (prompts 4272/4311). Fix: add `internal/autosvc/claude.go` writer (ANTHROPIC_BASE_URL/auth-token env + settings.json env block via bridge) + row in docs/user/04-clients.md.
2. **`~/.config/crush/crushrc` not tool-managed** — provider `add` blocks, env loop and `option request-timeout` live only in a hand-maintained file; a fresh machine/daemon run yields empty Crush (matches repeated "models not visible"). Fix: `internal/autosvc/crushrc.go` writer emitting delimited env-loop + provider block + sourcing `<id>-models.rc`; called from `writeClientConfigs` cli.go:544.
3. **Client-writer tests red** (codex non-idempotent clients.go:122-130 strip/re-add ordering; hermes/zed/deepai). Fix: make `replaceDelimitedBlock`/managed-ID strip preserve order and byte-stable output; run `go test ./internal/autosvc`.
4. **Zed & Codex/Hermes write literal API keys into user files** (zed.go:83-88 api_key+Authorization; hermes `.env`). Violates "keys in env only" (10023). Fix: env-var references where the client supports them; document otherwise.
5. **Coarena prep missing** (7714 research/prepare): no family entry/doc. Fix: add `coarena` Family stub in defaults.go + research section in docs/CLIENT-SUPPORT-RESEARCH.md.
6. **Native Crush can't rotate keys per request** on 429 (single key per account); only allowlist suppression. Fix: document + optionally generate multiple provider entries per account family in crushrc (crushrc writer above) with distinct names.
7. **Unprocessable-entity errors beyond base64 media not auto-fixed** (5541) — mediafix only scrubs base64. Fix: extend predicate/mediafix.go:194-199 to other known 422 payloads.
8. **No memory ceiling guard** (6976): add `debug.SetMemoryLimit`/GOMEMLIMIT in cmd/auto-services/main.go and cap dist builds.
9. **Media probes can still time out** (4269): per-modality timeout tie ProbeTimeout (15m) instead of cycle ctx; expose `media_probe_timeout` knob in settings defaults.go:37.
10. **`crushrc` request-timeout not configurable**: move to settings (`clients.crush.request_timeout`) once crushrc writer exists.
11. **Inconclusive capability probes leave vision off** (3776): force re-probe pass on inconclusive models (`Known=false`) — plan.go:98-111 currently backoffs rather than forcing.
12. **Doc drift**: docs/user/04-clients.md:14 implies tool writes `crushrc`; AGENTS.md:144/156 describe behavior the repo doesn't generate. Fix alongside gap 2.

Themes fully green: A (duplicates/free-only/env uniqueness), C core, D core, E (minus peer items), F. Weakest: B (Claude Code, coarena, deepai.org, crushrc ownership) and continuous verification (failing tests).
