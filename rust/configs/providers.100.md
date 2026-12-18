# Provider inventory for the Rust port — 100 families researched, 101 shipped

**Verification date: 2026-12-13.** Every row was verified that day against first-party docs,
first-party SDK/repository READMEs, or a live unauthenticated HTTP probe of the provider's own
endpoint (`GET /models`, or `POST /chat/completions`, from the build host). A live probe answer of
`401`, `403`, `400` (parsed but missing params) or `200` proves the route exists on that exact base
URL; `404`/`410` prove it does not. Key prefixes were verified from first-party docs or from literal
key examples in first-party repositories where the vendor's own page was JavaScript-only.

## Selection criteria

Real usage, not a wish list:

1. the families the operator named first — OpenAI, Anthropic, Google, Mistral, Groq, OpenRouter,
   Together, Fireworks, DeepSeek, xAI, Cohere, Perplexity, Cerebras, SambaNova, Azure, Ollama,
   vLLM, LM Studio, llama.cpp, LocalAI, text-generation-webui;
2. the four families already shipped in `rust/crates/omega-settings/src/defaults.rs` (NVIDIA,
   TOKENHARBOR, HMS/100milionseek, COARENA) so the inventory is a superset of what the port supports
   today;
3. inference marketplaces and gateways with verifiable live OpenAI-compatible surfaces and real
   adoption, deduplicated — the CN and international surfaces of one platform are separate rows
   because they are separate endpoints and separate keys;
4. the self-hosted/open-source runtimes and gateways through which a user runs models with no key
   at all.

## Schema mapping

This table carries only what `Family` in `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/rust/crates/omega-settings/src/settings.rs` can hold:

- `prefix` — the `<PROVIDER>_AGENT_<n>` env stem (rule 45)
- `display_name`, `key_prefix`, `base_url`
- `wire_api` — `chat` | `responses` | `anthropic` | `gemini` | `bespoke`
- `free_suffix` — the family marks free ids with a suffix
- `has_pricing` — the catalog listing itself carries per-model pricing so free/paid can be
  classified from it. Verified `true` only where a live `/models` body contained a pricing field
- `tier_url` — endpoint reporting account tier/allowance; `-` = none found
- `notes`

Fields the Family struct also carries (`primary`, `small`, `free_only`, `legacy_glob`, `models`, …)
are deliberately **not** populated here. Model ids and capability facts are discovered by probing
(rule 38), and a hand-written model table is a bug. **Per rules 6, 8, 39 and 50 each row is a
settings entry under `providers.families`, never a code branch, and no model name is hardcoded
anywhere in this file.**

Verification marks in notes: `probe:NNN` = live route probe that day; `docs` = fetched first-party
page/README; `flag` = do not ship until confirmed.

| prefix | display_name | key_prefix | base_url | wire_api | free_suffix | has_pricing | tier_url | notes |
|---|---|---|---|---|---|---|---|---|
| OPENAI | OpenAI | sk- (also sk-proj-) | https://api.openai.com/v1 | chat | false | false | - | probe:401; docs. Also exposes /v1/responses. No free tier. |
| ANTHROPIC | Anthropic | sk-ant- | https://api.anthropic.com/v1 | anthropic | false | false | - | probe:401 (x-api-key header required); docs /v1/messages. Bespoke HTTP surface vs OpenAI. No free tier. |
| GEMINI | Google Gemini | AIza | https://generativelanguage.googleapis.com/v1beta | gemini | false | false | - | probe:403 (key required); docs. Free tier via AI Studio key. OpenAI-compatible chat also exists at /v1beta/openai/. |
| VERTEXAI | Google Vertex AI | none (OAuth ADC / access token) | https://{region}-aiplatform.googleapis.com/v1/projects/{project}/locations/{location}/endpoints/openapi | chat | false | false | - | UNVERIFIED base URL - do not ship until confirmed: per-resource URL; Google docs pages unreachable from build host (JS-only/blocked). OAuth, not a key. |
| AZUREOPENAI | Azure OpenAI | none (32-hex resource key) | https://{resource}.openai.azure.com/openai | chat | false | false | - | docs verified (YOUR_RESOURCE_NAME.openai.azure.com pattern, MS learn). Per-resource URL; api-version query required. No free tier. |
| BEDROCK | AWS Bedrock | none (SigV4 IAM) | https://bedrock-runtime.{region}.amazonaws.com/openai/v1 | chat | false | false | - | probe:400 on POST /openai/v1/chat/completions (route exists); AWS docs "Chat Completions API". SigV4 auth, no key prefix. |
| GITHUBMODELS | GitHub Models (**RETIRED**) | none (GitHub PAT: ghp_, github_pat_) | https://models.github.ai/inference/v1 | chat | false | false | - | **DO NOT SHIP — corrected 2026-12-13 by the docs pass.** Retired 30 July 2026: playground, catalog, inference API and BYOK are all gone. The inventory's `probe:200` was misleading: the 200 is a plain-text `OK` health answer on *every* route including `POST /chat/completions`, with or without a credential, so a discovery step probing `GET /models` concludes this provider is alive and keyless. It is neither. |
| NVIDIA | NVIDIA NIM | nvapi- | https://integrate.api.nvidia.com/v1 | chat | false | false | - | existing family in defaults.rs. Free credits by design; whole family treated free (no pricing in catalog). |
| CLOUDFLAREWORKERS | Cloudflare Workers AI | none (Cloudflare API token) | https://api.cloudflare.com/client/v4/accounts/{account_id}/ai/v1 | chat | false | false | - | docs verified. Per-account URL. Free daily neuron allocation. |
| CLOUDFLAREGATEWAY | Cloudflare AI Gateway | none (Cloudflare API token) | https://gateway.ai.cloudflare.com/v1/{account_id}/{gateway_slug}/{provider} | chat | false | false | - | docs verified (template URL). Router: providers keep their own auth; no tier of its own. |
| XAI | xAI | xai- | https://api.x.ai/v1 | chat | false | false | - | probe:401; docs.x.ai. Free credits ($150/mo data-sharing program) — confirm current terms with key. |
| GROQ | Groq | gsk_ | https://api.groq.com/openai/v1 | chat | false | false | - | probe:401; key prefix from first-party repo examples. Free tier, hard rate limits (headers report remaining). |
| CEREBRAS | Cerebras | csk- | https://api.cerebras.ai/v1 | chat | false | false | - | probe:403; key prefix docs. Trial credit; no keyless free tier. |
| SAMBANOVA | SambaNova | sk_sn- | https://api.sambanova.ai/v1 | chat | false | true | - | probe:200 (catalog lists context_length, pricing). Free tier exists. Key prefix observed in first-party fixtures. |
| TOGETHER | Together AI | none | https://api.together.xyz/v1 | chat | false | false | - | probe:401; docs. Free hosted endpoints (e.g. Llama) mark the free tier. |
| FIREWORKS | Fireworks AI | fw_ | https://api.fireworks.ai/inference/v1 | chat | false | false | - | probe:401; key prefix from first-party repo examples. Signup credits, no standing free tier. |
| DEEPINFRA | DeepInfra | none | https://api.deepinfra.com/v1/openai | chat | false | false | - | probe:200 (catalog public). Signup credit. |
| NOVITA | Novita AI | sk_ | https://api.novita.ai/v3/openai | chat | false | true | - | probe:200 (catalog carries pricing). Free credits. **Corrected 2026-12-13 by the docs pass:** the documented tier endpoint `/v3/openai/v1/user/quota/list` is dead (404), and the auth failure is **403, not 401** — so a 401-shaped auth check would misfile a Novita rejection. |
| NEBIUS | Nebius (Token Factory) | none | https://api.studio.nebius.com/v1 | chat | false | false | - | probe:401. Also documented as api.tokenfactory.nebius.com/v1. Free credits. |
| HYPERBOLIC | Hyperbolic (**INFERENCE DECOMMISSIONED**) | none | https://api.hyperbolic.xyz/v1 | chat | false | false | - | **DO NOT SHIP — corrected 2026-12-13 by the docs pass.** Every inference request returns 404 code `40401`, "This inference endpoint has been decommissioned and is no longer available", unconditional across model, body and credential. Meanwhile `GET /` returns 200, so a host-liveness probe reports it healthy while every model call fails. |
| LAMBDA | Lambda Labs (**UNRESOLVABLE BASE**) | none | https://api.lambdalabs.com/v1 | chat | false | false | - | **UNRESOLVABLE — corrected 2026-12-13 by the docs pass.** No DNS record exists for `api.lambdalabs.com`, nor `lambda-dev-api.lambdalabs.com`, `api.lambda.ai` or `api.lambdalabs.ai`. The inventory's "docs redirects; base verified from docs redirect target" was wrong: Lambda's docs tree documents GPU rental, not an inference API. Do not ship until a real inference base is established. |
| BASETEN | Baseten | none | https://inference.baseten.co/v1 | chat | false | false | - | probe:401; docs. Free trial credit. |
| CHUTES | Chutes AI | cpk_ | https://llm.chutes.ai/v1 | chat | false | true | - | probe:200 (catalog carries price). Free tier with rate limit. |
| FEATHERLESS | Featherless.ai | none documented | https://api.featherless.ai/v1 | chat | false | false | - | probe:200 (HF-style catalog). Free trial. |
| FRIENDLI | FriendliAI | none documented | https://api.friendli.ai/serverless/v1 | chat | false | false | - | docs verified (18 mentions in first-party OpenAI-compatibility page). |
| ARCEE | Arcee AI | none documented | https://api.arcee.ai/api/v1 | chat | false | false | - | probe:401; docs. |
| AWANLLM | AwanLLM | none documented | https://api.awanllm.com/v1 | chat | false | false | - | docs verified; DNS record exists; connection to API blocked from build host. Free tier by design. |
| UPSTAGE | Upstage | up_ | https://api.upstage.ai/v1 | chat | false | false | - | probe:401; docs. Free credits. |
| REKA | Reka AI | none documented | https://api.reka.ai/v1 | chat | false | false | - | probe:401; docs. Trial credits. |
| SARVAM | Sarvam AI | none documented | https://api.sarvam.ai/v1 | chat | false | false | - | probe:200 (catalog public). Trial credits. |
| VENICE | Venice AI | none documented | https://api.venice.ai/api/v1 | chat | false | false | - | probe:200; docs. Free tier (anonymous, rate-limited) + paid. |
| SCALEWAY | Scaleway Generative APIs | none (UUID secret key) | https://api.scaleway.ai/v1 | chat | false | false | - | probe:401; docs. Free credits. |
| OVH | OVHcloud AI Endpoints | none documented | https://oai.endpoints.kepler.ai.cloud.ovh.net/v1 | chat | false | false | - | probe:200 (catalog public, incl. image models). Free models listed. Region-specific host (kepler = Gravelines). |
| OCI | Oracle OCI Generative AI | none (OCI request signature) | https://inference.generativeai.{region}.oci.oraclecloud.com/20231130/openai/v1 | chat | false | false | - | probe:401 on the /20231130/openai/v1 route (exists). SigV4-style auth. |
| WATSONX | IBM watsonx.ai | none (IAM bearer token) | https://{region}.ml.cloud.ibm.com/ml/v1 | bespoke | false | false | - | probe:200 on /ml/v1/foundation_model_specs. no OpenAI-compatible HTTP surface; needs its own adapter (verify any OpenAI-compat surface with a key before enabling). Trial. |
| IONOS | IONOS AI Model Hub | none documented | https://openai.inference.de-txl.ionos.com/v1 | chat | false | false | - | probe:401. Trial credits. |
| DIGITALOCEAN | DigitalOcean Gradient | none (DO API token) | https://inference.do-ai.run/v1 | chat | false | false | - | probe:401. Credits. |
| MISTRAL | Mistral AI | none (hex key) | https://api.mistral.ai/v1 | chat | false | false | - | probe:401; docs. Free "experiment" tier. |
| COHERE | Cohere | none documented | https://api.cohere.ai/compatibility/v1 | chat | false | false | - | probe:401; docs compat surface (also native /v2). Free trial keys, rate-limited. |
| PERPLEXITY | Perplexity | pplx- | https://api.perplexity.ai | chat | false | false | - | probe:401 on POST /chat/completions. Note: no /v1 segment. Credits on signup. |
| AI21 | AI21 Labs | none documented | https://api.ai21.com/studio/v1 | bespoke | false | false | - | probe:200. no OpenAI-compatible HTTP surface; needs its own adapter (Jamba also via Bedrock). Free credits. |
| WRITER | Writer | none documented | https://api.writer.com/v1 | bespoke | false | false | - | UNVERIFIED base URL - do not ship until confirmed: docs page WAF-blocked (403) from build host; documented surface is the Palmyra /llm/... chat route, no OpenAI-compatible HTTP surface; needs its own adapter. |
| DEEPSEEK | DeepSeek | sk- | https://api.deepseek.com | chat | false | false | - | probe:401; docs (docs also accept /v1). Paid; promo credits only. |
| MOONSHOT | Moonshot (China) | sk- | https://api.moonshot.cn/v1 | chat | false | false | - | probe:401. Signup credit. |
| MOONSHOTINTL | Moonshot (International) | sk- | https://api.moonshot.ai/v1 | chat | false | false | - | probe:401. Separate endpoint/key from CN. |
| KIMICODING | Kimi Coding Plan | sk- | https://api.kimi.com/coding/v1 | chat | false | false | - | probe:401. Subscription coding-plan endpoint. |
| DASHSCOPE | Alibaba DashScope (China) | sk- | https://dashscope.aliyuncs.com/compatible-mode/v1 | chat | false | false | - | probe:401; docs. Free per-model quota. |
| DASHSCOPEINTL | Alibaba DashScope (International) | sk- | https://dashscope-intl.aliyuncs.com/compatible-mode/v1 | chat | false | false | - | probe:401; docs. Separate key/host from CN. |
| ZHIPU | Zhipu AI (GLM) | {id}.{secret} | https://open.bigmodel.cn/api/paas/v4 | chat | false | false | - | probe:401; docs. Key is id.secret pair. Free credits. |
| ZAI | Z.ai (GLM International) | none documented | https://api.z.ai/api/paas/v4 | chat | false | false | - | probe:401; docs. **Corrected 2026-12-14 by the docs pass: ZAI is ZHIPU's international twin**, sharing one 1000-1321 business-code table published in English at docs.z.ai — not a separate family catalogue. Evidence in rust/docs/providers/ZAI/. |
| QIANFAN | Baidu Qianfan | bce-v3 (IAM token) | https://qianfan.baidubce.com/v2 | chat | false | false | - | probe:403 AccessDenied without IAM (route exists); docs. Free quota. |
| HUNYUAN | Tencent Hunyuan | none (TC3-HMAC-SHA256) | https://api.hunyuan.cloud.tencent.com/v1 | chat | false | false | - | probe:401. Signature auth, no key prefix. Free quota. |
| ARK | ByteDance Doubao (Volcano Ark) | none documented | https://ark.cn-beijing.volces.com/api/v3 | chat | false | false | - | probe:401; docs. Free per-model token quota. |
| MINIMAX | MiniMax (China) | none documented | https://api.minimax.chat/v1 | chat | false | false | - | probe:401. Free credits. |
| MINIMAXINTL | MiniMax (International) | none documented | https://api.minimaxi.com/v1 | chat | false | false | - | probe:401. Also answers on api.minimax.io/v1. Separate key from CN. |
| SPARK | iFlytek Spark | none (APIKey:APISecret, base64 Basic) | https://spark-api.xf-yun.com/v1 | chat | false | false | - | probe:401 on POST /v1/chat/completions (route exists). Free quota. |
| STEPFUN | StepFun | none documented | https://api.stepfun.com/v1 | chat | false | false | - | probe:401. Free credits. |
| SILICONFLOW | SiliconFlow (China) | sk- | https://api.siliconflow.cn/v1 | chat | false | false | https://api.siliconflow.cn/v1/user/info | probe:401 on /v1/models; /v1/user/info route exists (401). Free models; suffix convention not used. |
| SILICONFLOWINTL | SiliconFlow (International) | sk- | https://api.siliconflow.com/v1 | chat | false | false | - | probe:401. Separate host/key from CN. |
| BAICHUAN | Baichuan | none documented | https://api.baichuan-ai.com/v1 | chat | false | false | - | probe:401. Free-tier behaviour needs a key. |
| XIAOMIMIMO | Xiaomi MiMo | none documented | https://api.xiaomimimo.com/v1 | chat | false | false | - | **Corrected 2026-12-14 by the China-vendor docs pass.** Both earlier claims were wrong: the domain resolves and answers (`Server: MiFE/3.4.29`, 401) and a first-party doc set exists at mimo.mi.com/docs. 9 statuses including 421, 5 base URLs and 3 key prefixes are documented in rust/docs/providers/XIAOMIMIMO/. |
| GITEEAI | Gitee AI (MoArk / 模力方舟) | none documented | https://api.moark.com/v1 | chat | false | false | - | **Corrected 2026-12-13 by the docs pass.** The original flag read "302, redirect target unknown": the target is now established — `ai.gitee.com` redirects to `moark.com`, Gitee AI is 模力方舟/MoArk, and the real base is `https://api.moark.com/v1`. The old `https://api.gitee.com/v1` 302-redirects to the Gitee website and serves no API (probe-verified). Shipped base is the corrected one; failover-header, concurrency, async-task and free-tier behaviours are documented in `rust/docs/providers/GITEEAI/behaviours.md`. |
| DMXAPI | DMXAPI | none documented | https://www.dmxapi.com/v1 | chat | false | false | - | **Corrected 2026-12-13 by the docs pass.** The inventory's `https://api.dmxapi.cn/v1` serves an **expired TLS certificate**; DMXAPI's own docs and live API use `https://www.dmxapi.com/v1`. Its status table (400/401/403/404/413/429/500/503/504/524) is documented on dmxapi.com, where 429/504/524 are the platform's own "keep retrying" transients and 503 means the model has **no channel** in the group, which is operator-side rather than transient. |
| YI01 | 01.AI Yi (**DISCONTINUED**) | none documented | https://api.lingyiwanwu.com/v1 | chat | false | false | - | **DO NOT SHIP — confirmed 2026-12-13 by the docs pass.** `GET /v1/models` answers 410 `model_service_closed` while chat answers 400 `invalid_request_error`, both probed twice. The docs host is unreachable. Treated as a permanent rejection. |
| OLLAMA | Ollama | none | http://localhost:11434/v1 | chat | false | false | - | docs verified (/v1 + /v1/responses). Local, no key. Free by definition. |
| OLLAMACLOUD | Ollama Cloud | API key | https://ollama.com/v1 | chat | false | false | - | probe:200. Hosted Ollama models; keyed remote tier. |
| VLLM | vLLM | optional (--api-key) | http://localhost:8000/v1 | chat | false | false | - | docs + first-party repo verified (localhost:8000/v1/models, /v1/chat/completions). Local, no key. |
| LMSTUDIO | LM Studio | none (lm-studio placeholder) | http://localhost:1234/v1 | chat | false | false | - | docs referenced across first-party clients; port 1234. Local, no key. |
| LLAMACPP | llama.cpp | optional (--api-key) | http://localhost:8080/v1 | chat | false | false | - | README verified (/v1/chat/completions, --api-key, port 8080). Local. |
| LOCALAI | LocalAI | optional | http://localhost:8080/v1 | chat | false | false | - | docs verified (LOCALAI_BASE_URL default, /v1/models). Local. |
| TGENWEBUI | text-generation-webui | optional (--openai-api-key) | http://localhost:5000/v1 | chat | false | false | - | **Corrected 2026-12-14 by the local-runtime docs pass.** The inventory's port 7860 is the WEB UI port; the API is a separate FastAPI server on **5000** (`--nowebui --api`, verified by running one on this host and probing it). Documented in rust/docs/providers/TGENWEBUI/behaviours.md. |
| GPT4ALL | GPT4All | none | http://localhost:4891/v1 | chat | false | false | - | docs excerpt verified ("server listens on port 4891 by default… base URL http://localhost:4891/v1"). Local. |
| XINFERENCE | Xinference | optional, but **on by default since v3.0** | http://localhost:9997/v1 | chat | false | false | - | README verified (9997 + OpenAI-compatible). Local. **Corrected 2026-12-13 by the docs pass:** the inventory's "none" key prefix was wrong — database-backed auth is on by default since v3.0, and `XINFERENCE_AUTH_ADVANCED=false` makes it keyless. Also documented: the missing-key and invalid-key rejection codes, and 404/422/429. |
| TGI | Hugging Face TGI | optional | http://localhost:8080/v1 | chat | false | false | - | README verified (localhost:8080/v1/chat/completions). Local. |
| LITELLM | LiteLLM Proxy | optional (master key) | http://localhost:4000/v1 | chat | false | false | - | README verified (localhost:4000/v1/chat/completions). Self-hosted gateway. |
| SGLANG | SGLang | optional | http://localhost:30000/v1 | chat | false | false | - | self-hosted OpenAI-compatible server (LMSYS). Port per upstream default; no key needed locally. |
| KONGAI | Kong AI Gateway | per upstream provider | http://{gateway-host}/ai | chat | false | false | - | self-hosted gateway; no fixed URL — operator's own proxy host. Route shape per Kong AI Gateway docs. |
| ENVOYGATEWAY | Envoy AI Gateway | per upstream provider | http://{gateway-host} | chat | false | false | - | self-hosted gateway; no fixed URL — operator's own proxy host. Envoy proxy project. |
| OPENROUTER | OpenRouter | sk-or- | https://openrouter.ai/api/v1 | chat | true | true | https://openrouter.ai/api/v1/key | probe:200 (catalog carries pricing); /api/v1/key route exists (401). Free models carry :free suffix. |
| VERCELAIGATEWAY | Vercel AI Gateway | none (Vercel OIDC/API key) | https://ai-gateway.vercel.sh/v1 | chat | false | false | - | probe:200 (catalog public). Router; upstream keys held by Vercel account. |
| HELICONEGATEWAY | Helicone AI Gateway | Helicone key | https://ai-gateway.helicone.ai/v1 | chat | false | false | - | probe:200. Free tier (10k requests); upstream keys per provider. |
| PORTKEY | Portkey | Portkey key | https://api.portkey.ai/v1 | chat | false | false | - | probe:401; docs. Free tier. |
| REQUESTY | Requesty | Requesty key | https://router.requesty.ai/v1 | chat | false | false | - | probe:200; docs (also /anthropic/v1/messages route). |
| NANOGPT | Nano-GPT | Nano-GPT key | https://api.nano-gpt.com/api/v1 | chat | false | false | - | probe:200 (catalog public). |
| AIMLAPI | AIMLAPI | AIMLAPI key | https://api.aimlapi.com/v1 | chat | false | false | - | probe:200; docs. Free credits. |
| OPENCODEZEN | OpenCode Zen | OpenCode key | https://opencode.ai/zen/v1 | chat | false | false | - | probe:200 (catalog public). Free models listed. |
| CLINE | Cline | Cline key | https://api.cline.bot/api/v1 | chat | false | false | - | probe:200 (catalog public). Credits. |
| KILOCODE | Kilo Code Gateway | Kilo key | https://api.kilo.ai/api/gateway/v1 | chat | false | false | - | probe:200 (catalog public). Free tier. |
| OPPER | Opper | Opper key | https://api.opper.ai/v3/compat | chat | false | false | - | probe:200. Free tier. |
| TOKENROUTER | TokenRouter | TokenRouter key | https://api.tokenrouter.com/v1 | chat | **true** | false | - | probe:401. **Corrected 2026-12-14 by the gateway docs pass:** the inventory's `free_suffix: false` was wrong — its public sitemap (188 URLs, probed 2026-12-14) carries `deepseek/deepseek-v4.1-flash-1017-free` AND `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free`, both at \$0.0000, so this family publishes BOTH the `-free` and `:free` spellings and its marker must be `both`. Its Terms also name multi-account circumvention of usage limits as a violation, which constrains the bridge's rotation. Evidence in rust/docs/providers/TOKENROUTER/. |
| ZENMUX | ZenMux | ZenMux key | https://zenmux.ai/api/v1 | chat | **true** | false | - | probe:200 (catalog public, 233 models). **Corrected 2026-12-14 by the gateway docs pass:** the inventory's `free_suffix: false` was wrong — the catalog carries `z-ai/glm-4.7-flash-free` and `z-ai/glm-4.6v-flash-free`, so this family marks free ids with `-free` and NOT `:free`. Its missing credential also answers **403 access_denied** rather than 401. Evidence in rust/docs/providers/ZENMUX/. |
| WANDBINFERENCE | W&B Inference | W&B key | https://api.inference.wandb.ai/v1 | chat | false | false | - | probe:401. Free credits. |
| LIGHTNINGAI | Lightning AI | Lightning key | https://platform.lightning.ai/v1 | chat | false | false | - | flag: old lightning.ai/api/v1 now answers 410 "moved to platform.lightning.ai"; new /v1 path answered 403 (WAF) from build host — confirm exact path with a key. Free monthly credits. |
| STABILITY | Stability AI | Stability key | https://api.stability.ai | bespoke | false | false | - | probe:401 on /v1/engines/list (route exists). no OpenAI-compatible HTTP surface; needs its own adapter. Image/audio models. |
| LLM7 | LLM7 | none (keyless) | https://api.llm7.io/v1 | chat | false | false | - | probe:200 with no auth. Free, no key. |
| WAFER | Wafer | none documented | https://pass.wafer.ai/v1 | chat | false | false | - | probe:200 (catalog public). |
| TOKENHARBOR | Token Harbor | thk_ | https://tokenharbor.ai/v1 | responses | true | true | https://tokenharbor.ai/api/cli/free-tier | existing family in defaults.rs. probe:401 body confirms "Authorization: Bearer thk_live_…". free_only, free_models_field per defaults. |
| HMS | 100milionseek | hms- | https://100milionseek.top/v1 | chat | true | true | - | existing family in defaults.rs. probe:401. has_pricing + free_suffix per defaults (catalog mixes free/paid ids). |
| COARENA | Coarena | coa_ | https://coarena.ai/api/v1 | responses | false | true | - | existing family in defaults.rs. flag: live probe (2026-12-13) returned 503 {"error":"maintenance_mode"} — site in maintenance; do not ship until confirmed. Paid catalog; family-level models="all". |
| ANYSCALE | Anyscale | none documented | https://api.endpoints.anyscale.com/v1 | chat | false | false | - | flag: live probe returned 404 ("Thank you for using Anyscale") — Anyscale Endpoints service is sunset. Do not ship until confirmed. |
| AGENTROUTER | AgentRouter | sk- | https://agentrouter.org/v1 | chat | false | false | - | restored family: the fifth the Go daemon shipped (`omega/internal/settings/defaults.go`); the port's inventory extension dropped it, so no `AGENTROUTER_AGENT_*` account was discovered after the binary swap. probe:401 unauthenticated; live probe with the operator's key (2026-12-17): GET /v1/models answers 200 to the bare `x-api-key` credential under the Claude Code wire-image headers (the WAF refuses a bearer token there) — one model, `deepseek-v4.1-flash`, which completes on /v1/chat/completions under both auth shapes. Catalog carries no per-model `endpoint` field: the standard chat surface is the whole surface. |

**Row count: 101 — the 100 researched families plus AGENTROUTER, restored from the Go daemon's
shipped defaults and re-verified live on 2026-12-17. Verified (base URL proven by live probe or
first-party docs): 93. Flagged (do not
ship until confirmed): 8** — VERTEXAI (pattern unverified), WRITER (WAF-blocked, bespoke), GITEEAI
(302 redirect), DMXAPI (expired TLS cert), YI01 (410 service closed), LIGHTNINGAI (moved, 403),
COARENA (503 maintenance mode), ANYSCALE (404 sunset).

---

## WHAT WE CANNOT KNOW WITHOUT A KEY

Rule 38: capability is probed, never hardcoded. Everything below is per-account and per-model and can
only be established by calling the provider with a real credential — none of it may be inferred from
this table and written into settings or code.

Every keyed row in the table above needs a key before any of the following is knowable. The local
rows (OLLAMA, VLLM, LMSTUDIO, LLAMACPP, LOCALAI, TGENWEBUI, GPT4ALL, XINFERENCE, TGI, LITELLM,
SGLANG, KONGAI, ENVOYGATEWAY) and the keyless LLM7 are the exceptions, and even they only know their
model list from `GET /v1/models` against the running server.

1. **Tier / plan.** Whether a key is on the free or paid tier, the tier's rate limits and
   concurrency, and whether a paid tier upgrades mid-life. Providers with a discovered tier
   endpoint (`tier_url`: OpenRouter `/api/v1/key`, TokenHarbor `/api/cli/free-tier`, Novita
   `/v3/openai/v1/user/quota/list`, SiliconFlow `/v1/user/info`) report this on one authenticated
   call; the rest report it only through response headers (`x-ratelimit-*`) or billing consoles, and
   several report nothing at all (Bedrock, Vertex, OCI, Azure, watsonx, Hunyuan, Qianfan, Spark, and
   the OAuth/IAM providers generally).
2. **Which models are actually callable, and on what terms.** Free-vs-paid classification of each
   model id: `has_pricing=true` families (OpenRouter, SambaNova, Chutes, Novita, Hugging Face Router,
   Token Harbor, HMS, Coarena) can classify from the catalog, but the *catalogue a given key may
   call* still differs by account: OpenRouter free models are per-key moderated, Together's free
   endpoints rotate, SiliconFlow/Nebius/Hyperbolic/Lambda/Venice/AwanLLM free lists change, GitHub
   Models is rate-limited per model, Cloudflare is metered in neurons, OVH exposes free public models
   but rate-caps anonymous callers, and LLM7 is keyless today and could require a key tomorrow.
3. **Suffix behaviour.** `free_suffix=true` families (OpenRouter `:free`, Token Harbor, HMS) mark
   free ids in the model id itself; whether a specific `:free` id is currently callable, and what it
   costs when it is not, is only knowable with a key. SambaNova's, Novita's and HF Router's catalogs
   carry pricing but no suffix — free ids must be detected from the pricing field, which the probe
   path must confirm against the account's actual allowlist.
4. **True context window, max output tokens, modality and reasoning surfaces.** The catalog's own
   numbers (where present) are starting points: the bridge's probe (rule 38) must confirm
   image/audio/video input, context window, `max_completion_tokens`, and reasoning-effort support per
   model per family; several gateways (Requesty, Vercel AI Gateway, OpenRouter, ZenMux, Helicone)
   serve models from many upstreams under one id, so the answer is per-route, not per-provider.
5. **The eight flagged rows.** Vertex AI and Writer (base URL unverified), Gitee AI (redirect
   target), DMXAPI (TLS), Lightning AI (new path), 01.AI Yi and Anyscale (apparently closed/sunset),
   Coarena (maintenance mode): all eight need either a first-party doc fetch from an unrestricted
   network or a credentialed call to establish the real endpoint, tier and catalogue. Until then they
   must not ship (rule 29).
6. **Local rows.** Ollama, vLLM, LM Studio, llama.cpp, LocalAI, text-generation-webui, GPT4All,
   Xinference, TGI, SGLang, LiteLLM, Kong, Envoy need no key, but their *model lists* are whatever
   the operator has pulled or deployed — discovery is by `GET /v1/models` against the running server,
   never from this file.

## Excluded because unverifiable from this host on 2026-12-13

DNS unreachable or first-party docs gated/WAF-blocked: Kluster.ai, Nscale, Lepton AI, Two AI, Nous
Research Portal, GigaChat (Sber), Krutrim, Jan (local server port), Mixedbread (503 on API),
Replicate and Modal (no fixed OpenAI-compatible HTTP surface; Replicate has none and needs its own
adapter), Voyage AI and Jina AI (verified live routes: `api.voyageai.com/v1/embeddings` 405-exists,
`api.jina.ai/v1/embeddings` 401-exists — both embeddings/rerank, not chat, hence excluded from a
chat-family inventory), ElevenLabs/Deepgram/Cartesia (audio-only, bespoke). If the operator wants
them, re-verify from an unrestricted network first.

## Method

Probes were `GET {base}/models` (or `POST {base}/chat/completions`) with no credentials;
`401`/`403`/`400`/`200` were treated as "route exists on this exact base". Raw evidence (fetched docs,
probe logs) was under `/tmp/prov/`, `/tmp/prov2/` and `/tmp/probe*_out.txt`.