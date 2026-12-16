# Provider documentation progress — resumable ledger

> **COMPLETED (2026-12-16, doc-truth audit).** The resume work this ledger
> existed for is finished: the command below now prints **zero folders** —
> all 100 provider folders carry content in `status-codes.md`, `messages.md`
> and `behaviours.md` (measured 2026-12-16 with this file's own command). The
> two lists under "Folders WITH content" / "Folders still EMPTY" and the
> agent-to-scope map are kept below as the historical resume record; the
> "still EMPTY" list is **stale — none of those folders is empty anymore**.

The per-folder documentation work (NEXT-BIG-THING.md parts 8/9/10) is done by five
read-and-write agents, each owning 20 non-overlapping folders under
`rust/docs/providers/`. Provider-side limits on `stepfun-ai/step-5-preview`
benched all five accounts repeatedly (16:10, 16:46, 16:48 windows), so an agent
dies mid-batch. **This file is the resume record**: it names, per agent, what was
finished and what remains, so a resumed agent picks up exactly where it stopped
rather than redoing or skipping work.

Measured after the last failure wave: **35 of 100 folders carry content
(1,937 rows total), 65 folders still hold only the skeleton header row.**
*(superseded — see the completion banner above: 100 of 100 now carry content.)*

## Folders WITH content — do not redo unless asked

AIMLAPI, ANTHROPIC, ARCEE, ARK, CHUTES, CLINE, DASHSCOPE, DASHSCOPEINTL, DEEPSEEK,
HUNYUAN, KILOCODE, KIMICODING, LIGHTNINGAI, LITELLM, LLM7, MISTRAL, MOONSHOT,
MOONSHOTINTL, NANOGPT, OPENAI, OPPER, OPENCODEZEN, OPENROUTER, PERPLEXITY,
PORTKEY, REQUESTY, SILICONFLOWINTL, SPARK, STEPFUN, TOKENHARBOR, TOKENROUTER,
WANDBINFERENCE, XAI, ZHIPU, and the remainder of the 35 (verify with the count
command below).

## Folders still EMPTY — resume here *(historical: every folder below carried content as of 2026-12-16)*

AI21, ANYSCALE, AWANLLM, AZUREOPENAI, BAICHUAN, BASETEN, BEDROCK, CEREBRAS,
CLOUDFLAREGATEWAY, CLOUDFLAREWORKERS, COARENA, COHERE, DEEPINFRA, DIGITALOCEAN,
DMXAPI, ENVOYGATEWAY, FEATHERLESS, FIREWORKS, FRIENDLI, GEMINI, GITEEAI,
GITHUBMODELS, GPT4ALL, GROQ, HELICONEGATEWAY, HMS, HYPERBOLIC, IONOS, KONGAI,
LAMBDA, LLAMACPP, LMSTUDIO, LOCALAI, MINIMAX, MINIMAXINTL, NEBIUS, NOVITA,
NVIDIA, OCI, OLLAMA, OLLAMACLOUD, OVH, PORTKEY*, QIANFAN, REKA, SAMBANOVA,
SCALEWAY, SGLANG, SILICONFLOW, TGENWEBUI, TGI, TOGETHER, UPSTAGE, VERCELAIGATEWAY,
VERTEXAI, VLLM, WATSONX, WRITER, XIAOMIMIMO, XINFERENCE, YI01.

(* a folder can appear in both lists when one of its three documents has content
and the other two do not; always check the file, not the list.)

## Agent-to-scope map

| Agent | Its 20 folders | Last known state |
|---|---|---|
| pepper-docs-providers-1 | OPENAI, ANTHROPIC, GEMINI, AZUREOPENAI, BEDROCK, GITHUBMODELS, NVIDIA, CLOUDFLAREWORKERS, CLOUDFLAREGATEWAY, XAI, GROQ, CEREBRAS, SAMBANOVA, TOGETHER, FIREWORKS, DEEPINFRA, NOVITA, NEBIUS, HYPERBOLIC, LAMBDA | benched at 16:48 |
| madeline-docs-providers-2 | BASETEN, CHUTES, FEATHERLESS, FRIENDLI, ARCEE, AWANLLM, UPSTAGE, REKA, SARVAM, VENICE, SCALEWAY, OVH, OCI, WATSONX, IONOS, DIGITALOCEAN, MISTRAL, COHERE, PERPLEXITY, AI21 | benched at 16:47 |
| jacopo-docs-providers-3 | DEEPSEEK, MOONSHOT, MOONSHOTINTL, KIMICODING, DASHSCOPE, DASHSCOPEINTL, ZHIPU, ZAI, QIANFAN, HUNYUAN, ARK, MINIMAX, MINIMAXINTL, SPARK, STEPFUN, SILICONFLOW, SILICONFLOWINTL, BAICHUAN, XIAOMIMIMO, GITEEAI | benched at 16:10, resumed, benched again |
| saskia-docs-providers-4 | DMXAPI, YI01, OLLAMA, OLLAMACLOUD, VLLM, LMSTUDIO, LLAMACPP, LOCALAI, TGENWEBUI, GPT4ALL, XINFERENCE, TGI, LITELLM, SGLANG, KONGAI, ENVOYGATEWAY, OPENROUTER, VERCELAIGATEWAY, HELICONEGATEWAY, PORTKEY | benched at 16:46 |
| sofia-docs-providers-5 | REQUESTY, NANOGPT, AIMLAPI, OPENCODEZEN, CLINE, KILOCODE, OPPER, TOKENROUTER, ZENMUX, WANDBINFERENCE, LIGHTNINGAI, STABILITY, LLM7, WAFER, TOKENHARBOR, HMS, COARENA, ANYSCALE, WRITER, VERTEXAI | benched at 16:46 |

## The command that re-measures

```sh
cd rust/docs && for d in providers/*/; do
  n=$(cat "$d"status-codes.md "$d"messages.md "$d"behaviours.md 2>/dev/null | grep -c "^| ")
  if [ "$n" -le 3 ]; then basename "$d"; fi
done
```

Prints the folders still holding only a skeleton header row — that is the
outstanding work, computed rather than remembered.

## Standing rule for the resumed agents

Re-read a file before editing it, so a newer state is never overwritten; keep
every row cited to a URL or a probe result; and mark TRANSIENT OVERLOAD apart from
PERMANENT REJECTION, because that distinction is what the routing decision turns on.