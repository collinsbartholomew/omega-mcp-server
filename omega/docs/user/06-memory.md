# 6. Context management: PROGRESS.md and compaction

Goal: cut token cost without losing what matters. The MCP cannot rewrite a
client's conversation window, so it provides the durable half: a hidden ledger,
structured checkpoints, search, and triggers the agent acts on.

```mermaid
flowchart TD
  A[Agent works] --> B{turns/tokens near budget?}
  B -- no --> A
  B -- yes --> C[Agent calls context_compact<br/>with decisions, facts, questions, errors, files]
  C --> D[Store appends to PROGRESS.md<br/>writes checkpoint JSON<br/>verifies nothing lost]
  D --> E[Returns compact digest]
  E --> F[Agent continues with<br/>digest + last turns;<br/>old tool output dropped]
  F --> A
  A -. reads .-> G[(.omega/progress/PROGRESS-session.md)]
  C -. search .-> G
```

## Layout

```
<workspace>/.omega/            # 0700, self-ignored (.omega/.gitignore contains "*")
  progress/
    PROGRESS-<session>.md      # 0600 append-only ledger with stable ids
    index.json                 # session -> file, goal, updated_at, checkpoints
  summaries/
    CP1-<session>.json         # structured checkpoint (decisions/facts/...)
```

## Ledger shape

```markdown
## Goal
Ship the bridge and client writers.

## Decisions
- D1 least_used rotation chosen for fairness
## Facts / Verified
- F1 Token Harbor tier endpoint is /api/cli/free-tier
## Open questions
- Q1 Antigravity App endpoint scope
## Errors / dead ends
- E1 A toggleable thinking flag silently disabled reasoning
## Checkpoints
- CP1 2026-12-07T… turns=24 est_tokens=70000 dropped_bytes=91234
```

## MCP tools

| Tool | Input | Effect |
|---|---|---|
| `memory_instructions` | — | the memory discipline block (paste into the agent prompt) |
| `progress_read` | session, section?, digest_only? | read the ledger / one section / the digest |
| `progress_append` | session, section, entry | append one line, returns its id |
| `progress_set_goal` | session, goal | replace the Goal section |
| `context_compact` | session, summary, decisions[], facts[], questions[], errors[], files[], commands[], turns, estimated_tokens | persist checkpoint, verify invariants, return digest + metrics |
| `memory_search` | session, query, limit | search ledger + checkpoints |
| `context_status` | session, turns, estimated_tokens, context_window | is compaction due? why? |

## Compaction policy

```jsonc
"memory": {
  "enabled": true,
  "redact": true,
  "compaction": {
    "after_turns": 20,
    "token_budget_pct": 70,
    "token_budget_tokens": 90000,
    "keep_turns": 5,
    "tool_output_cap_bytes": 8192,
    "strategy": "model"           // or "deterministic"
  }
}
```

Triggers: turn count, estimated tokens, or percentage of the model window. The
agent keeps the last `keep_turns` turns verbatim, replaces oversized tool outputs
with digests, and relies on `memory_search` for anything older. The ledger is
never truncated; nothing is lost, only moved out of the live window.

## System-prompt block

`memory_instructions` returns (also shipped in the MCP tools):

> At session start read PROGRESS via progress_read; update it as you work. After a
> milestone, decision, verified fact, failed approach or command result, append
> one line. When context_status says compaction is due, call context_compact with
> decisions, facts, open questions, errors and files — never drop decisions,
> open questions, goal changes or errors. Use memory_search to retrieve anything
> compacted away. Never store secrets.

## Safety

- Redaction of `nvapi-`, `thk_live_`, `sk-`, bearer tokens and `password=`
  before anything is persisted.
- Invariant check: every supplied item must exist in the ledger after the write,
  otherwise the compaction is rejected.
- Per-session locks, atomic temp+rename writes, size caps (ledger 1 MiB,
  checkpoint 256 KiB, search results bounded).
