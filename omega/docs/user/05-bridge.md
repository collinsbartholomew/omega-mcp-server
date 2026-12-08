# 5. The bridge: one endpoint, every account

The bridge lets any client use your accounts even if it cannot take a custom
provider. It runs in-process with the daemon (`bridge.enabled`) or standalone.

```mermaid
flowchart LR
  C1[OpenAI-style client] -->|/v1/chat/completions| B[bridge :8091]
  C2[Antigravity CLI] -->|/v1beta/models/*:generateContent| B
  C3[MCP client] -->|stdio tools| B
  B --> R{Rotation}
  R --> A1[tokenharbor 5<br/>free, has allowance]
  R --> A2[tokenharbor 2<br/>borderline]
  R --> A3[nvidia 1..5<br/>free by definition]
```

## Endpoints

| Method | Path | Purpose |
|---|---|---|
| GET | `/v1/models` | OpenAI model list (`id`, `free`, `context_length`) |
| POST | `/v1/chat/completions` | OpenAI chat (stream passthrough) |
| GET | `/v1beta/models` | Gemini model list |
| POST | `/v1beta/models/{model}:generateContent` | Gemini generate (translated) |
| POST | `/v1beta/models/{model}:streamGenerateContent` | Gemini streaming (translated SSE) |
| GET | `/v1/limits` | per-account tier and active limits |
| GET | `/healthz` | liveness + model count |

Auth (mandatory when enabled): `Authorization: Bearer <token>`,
`x-goog-api-key: <token>`, or `?key=<token>`. A request is accepted when **any
of the three sources carries the correct token** — a client that mixes an old
bearer header with a fresh `x-goog-api-key` still gets through. Tokens come
from `bridge.auth_token` / `OMEGA_BRIDGE_AUTH_TOKEN`. Client credentials are
never forwarded upstream.

The bridge refuses to start when no auth token is configured (the daemon logs
an actionable error instead of silently serving your paid keys to the local
network). Only an explicit `allow_anonymous` setting disables the check — set
it deliberately, e.g. for a loopback-only test rig.

## Limits and safety rails

| Behaviour | Detail |
|---|---|
| Request body cap | 32 MiB on OpenAI and Gemini bodies; larger requests get `413` instead of a silently truncated parse |
| Streaming | `stream:true` or upstream `text/event-stream` responses are flushed chunk-by-chunk (`X-Accel-Buffering: no`), so SSE tokens reach the client as they are produced |
| Upstream timeouts | Response headers must arrive within 30 s; non-streaming calls are capped at 120 s total. Streaming calls have no total deadline |
| Error pass-through | Client errors (400/404, …) are passed through untouched and never rotate or bench an account |

## Rotation

For each request the bridge builds the eligible account set for that model:

```
eligible = account.tier can serve free/paid
         ∧ account allowance not exhausted
         ∧ account free-model list (if provided) contains the model
         ∧ no active account limit
         ∧ no active model limit for this account
         ∧ not cooling down after a rate limit
```

Then it orders the set by `bridge.rotation` (`least_used` default,
`round_robin`, `sticky`), sends the request, and on any provider rate/account
limit — `429`, `402`, `403` or a `5xx` — cools that account down
(`bridge.cooldown`, or the upstream `Retry-After` when the provider sends one)
and tries the next.

If every eligible account refused, the client gets a `429` (Gemini:
`RESOURCE_EXHAUSTED`) carrying the **largest** `Retry-After` seen across the
failed upstream responses, so clients can back off without hammering the
rotation. Other upstream failures surface as `503`.

## Examples

```sh
TOKEN=$(omega-auto-services config get bridge.auth_token | tr -d '"')
curl -s http://127.0.0.1:8091/v1/models -H "Authorization: Bearer $TOKEN" | jq '.data[].id'

curl -s http://127.0.0.1:8091/v1/chat/completions \
  -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"model":"tokenharbor/deepseek-v4.1-flash:free","messages":[{"role":"user","content":"hi"}]}' | jq '.choices[0].message.content'
```

Gemini shape (what Antigravity CLI sends):

```sh
curl -s "http://127.0.0.1:8091/v1beta/models/tokenharbor/deepseek-v4.1-flash:free:generateContent?key=$TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"contents":[{"role":"user","parts":[{"text":"hi"}]}]}' | jq '.candidates[0].content.parts[0].text'
```

## MCP tools exposed by the bridge

| Tool | Purpose |
|---|---|
| `list_models` | catalog with free flags and context size |
| `chat` | one completion through rotation |
| `limits_status` | account tier/limit snapshot |
| `memory_*` | the full context-management tool set (see [06-memory.md](06-memory.md)) |

Register it in any MCP client:

```json
{"mcpServers": {"omega": {"command": "/path/to/omega-auto-services", "args": ["bridge", "mcp"]}}}
```

## Catalog resilience

The model list is refreshed periodically from every account's `/models`.
Models are only served when the account's tier allows them (free/paid,
exhaustion state, per-account and per-model limits) **and** when the daemon's
`models_enabled` flag allows that account — unknown flags are tolerated, a
known `false` hides the account's models. When an account's model-list fetch
fails, the previously served models for that account are kept instead of
clearing the catalog, so a transient provider hiccup never empties
`/v1/models`.

## Turning it on

```sh
omega-auto-services config set bridge.auth_token "$(openssl rand -hex 24)"
omega-auto-services config set bridge.enabled true
omega-auto-services config set bridge.models all       # optional: include paid models
# standalone instead of daemon-embedded:
omega-auto-services bridge run
```

## Model ids

`<family>/<model>`, e.g. `tokenharbor/deepseek-v4.1-flash:free`,
`nvidia1/z-ai/glm-5.3-flash`. Bare model ids are accepted when unambiguous.
