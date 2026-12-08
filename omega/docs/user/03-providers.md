# 3. Providers: what differs and how Omega handles it

Providers are declared as *families* in `settings.providers.families`. Each
family has its own capabilities; the daemon and bridge branch on them instead of
assuming one API shape.

## Capability matrix

| | NVIDIA (integrate.api.nvidia.com) | Token Harbor (tokenharbor.ai) |
|---|---|---|
| Accounts | `NVIDIA_AGENT_N` | `TOKENHARBOR_AGENT_N` |
| Key shape | `nvapi-…` | `thk_live_…` |
| Catalog | `/v1/models` | `/v1/models` |
| Pricing metadata | **none** (`has_pricing: false`) → whole family is free | per-model pricing (`has_pricing: true`) |
| Free marker | none | ids end in `:free` when free |
| Paid models | — | present, gated by plan |
| Tier endpoint | — (`tier_url` empty → free) | `GET /api/cli/free-tier` |
| Free model list per key | — | `models` in the allowance response (`free_models_field: true`) |
| Chat API | `/v1/chat/completions` (`wire_api: chat`) | chat **and** `/v1/responses` (`wire_api: responses`) |
| Rate limits | 429/503 overload → provider pause | 60/min, 1,800/h per account; free allowance per 7 days |
| Exhaustion signal | 429/503 | `exhausted`, `plan_exhausted`, `models_enabled`, `reset_at` |

## Provider-specific behaviour in code

| Concern | NVIDIA | Token Harbor | Where |
|---|---|---|---|
| Free classification | all models free (no pricing) | pricing == 0 or `:free` suffix | `allowedModels`, `catalog` |
| Free-model gating per key | n/a | skip a model when it is not in the allowance `models` list | `AccountState.CanServe`, bridge `eligible` |
| Free disabled account-wide | n/a | `models_enabled=false` blocks free models | `CanServe` |
| Plan/quota limit | — | `plan_exhausted`/`exhausted` + `reset_at` become account limits | `tier.go` |
| Limit discovery | 429/503/402 on probe | same + allowance endpoint | `probe.go`, `limits` |
| Codex `wire_api` | `chat` | `responses` | `settings.Family.WireAPI` |
| Media models | `ai.api.nvidia.com/v1/genai/...` for image/audio/video | chat only | `probe.go` |
| Context window source | curated table + `/models` | `context_length` in catalog | `state.go`, `catalog` |

## Adding a provider family

```jsonc
// ~/.config/omega/settings.json
"providers": {
  "families": [
    {
      "prefix": "MYPROVIDER",
      "display_name": "My Provider",
      "key_prefix": "mp-",
      "base_url": "https://api.myprovider.com/v1",
      "client_base_url": "https://api.myprovider.com/v1",
      "free_only": false,
      "has_pricing": true,
      "free_suffix": false,
      "wire_api": "chat",
      "tier_url": "",              // optional plan endpoint
      "legacy_glob": "",           // optional legacy key files
      "enabled": true
    }
  ],
  "max_accounts": 99,
  "models": "free_only",           // or "all"
  "tier_recheck_interval": "1h"
}
```

Then export `MYPROVIDER_AGENT_1=mp-...` and run `omega-auto-services once`.
Family capabilities are validated at load; unknown fields are rejected so typos
surface immediately.

## Allowance and exhaustion, concretely

```sh
curl -s https://tokenharbor.ai/api/cli/free-tier \
  -H "Authorization: Bearer $TOKENHARBOR_AGENT_1" | jq '{exhausted, used_pct, models, reset_at}'
```

Typical states you will see:

| Response | Meaning | What Omega does |
|---|---|---|
| `exhausted:false` | free allowance available | lists free models, rotation prefers this account |
| `exhausted:true` | free allowance spent | free models dropped for that key until `reset_at`; bridge skips it |
| `models_enabled:false` | free models disabled for the account | free models dropped; paid (if on plan) still allowed |
| `on_plan:true` | paid plan | paid models eligible when `providers.models = "all"` |
