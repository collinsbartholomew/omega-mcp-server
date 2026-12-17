# Context management for Omega MCP: research, design, and step-by-step plan

Status: researched and designed; **implemented** (status line corrected 2026-12-16
by the doc-truth audit — it said "implementation queued"). The Go tree ships
`internal/memory` and the MCP ledger tools (TRACEABILITY.md row 16: Done,
server-side half), and the Rust port implements the same surface:
`omega-memory`'s `append`/`read`/`compact`/`search`
(`rust/crates/omega-memory/src/lib.rs:200,225,314,367`) with the ledger tools
registered in `rust/crates/omega-agent-studio/src/bridgemcp.rs`. This document
is the contract for the implementation so no requirement is lost.

## 1. Problem and evidence

Long agent sessions degrade in two ways: cost (every turn re-sends the whole
history) and attention ("context rot": recall accuracy falls as the window
fills). Anthropic's context-engineering guidance (Sep 2025) states the goal as
"the smallest set of high-signal tokens that maximize the likelihood of the
desired outcome", and names three techniques for long-horizon work:

- **Compaction** — summarize a near-full window and restart with the summary
  plus the few most recently touched files; discard redundant tool output.
- **Structured note-taking (agentic memory)** — the agent writes durable notes
  outside the window (a NOTES.md / to-do list) and re-reads them later; this is
  what makes multi-hour coherence possible after resets.
- **Sub-agents** — isolated windows returning distilled summaries.

Sources: https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents
(context rot: https://research.trychroma.com/context-rot; memory tool:
https://platform.claude.com/cookbook/tool-use-memory-cookbook). The MCP "memory"
server pattern (entities/relations/observations persisted outside the window)
corroborates the external-memory approach.

## 2. Requirements distilled from the user's instruction

1. A **hidden, unique PROGRESS.md** file, owned by the MCP, that the agent can
   read to remember anything it may have forgotten.
2. The **live context must be compacted after a certain number of requests** so
   nothing is lost but anything unnecessary is removed, materially shrinking the
   context window.
3. The **system prompt must steer** this behaviour (read/update/compact).
4. **Deep research and analysis, documented step by step**, with the design
   expanded beyond the seed idea.
5. Implement it **inside our MCP server** (and therefore available to the bridge
   and every client that registers the Omega MCP).

## 3. Design

### 3.1 On-disk artifacts (hidden, unique, durable)

```
<workspace>/.omega/                 # 0700, hidden
  .gitignore                        # contains "*" so the dir can never be committed
  progress/
    index.json                      # session -> {file, goal, updated_at, checkpoints}
    PROGRESS-<session>.md           # 0600, append-only ledger, one per session
  summaries/
    CP-<session>-<n>.json           # structured compaction checkpoints (machine readable)
```

- Unique per session: `<session>` is the MCP session id (or a generated UUID);
  the index maps client/session so a reconnecting agent finds its file.
- Hidden and safe: dot-directory, files 0600, directory 0700, `.omega/.gitignore`
  containing `*` prevents accidental commits without touching the repo's own
  `.gitignore` (no silent edits to user files).
- Durable: never truncated. Compaction removes duplication from the live window,
  never from the ledger. Retrieval is available via `memory_search`.

### 3.2 PROGRESS.md schema (stable IDs make losslessness checkable)

```markdown
# Progress — <project> / session <id>
<!-- omega:meta {"created":"...","updated":"...","model":"..."} -->

## Goal
<one paragraph, updated in place>

## Plan            <!-- checklists; items get ids P1, P2 ... -->
- [ ] P1 ...

## Decisions       <!-- D1, D2 ... one line each + rationale -->
- D1 ...

## Facts / Verified <!-- F1 ... with source (file:line, URL) -->
- F1 ...

## Open questions  <!-- Q1 ... -->
- Q1 ...

## Files touched   <!-- path -> why; kept compact -->
## Commands run    <!-- significant commands + outcome, not raw output -->
## Errors / dead ends <!-- E1 ... so the agent never repeats them -->

## Checkpoints     <!-- appended by compaction: CP1, CP2 ... each links a summaries file -->
- CP1 <timestamp> -> summaries/CP-<session>-1.json (n turns, n tokens dropped)
```

Rules:
- Append-only for `Checkpoints`, `Errors`, `Commands`; in-place update only for
  `Goal`, `Plan` status, `Decisions`, `Facts`, `Open questions`.
- Entries are one line where possible, with ids; long evidence goes to the
  summaries file and is referenced by id, not copied.
- Secrets never enter the ledger (redaction pass; reuse the logger's secret
  regexes for `nvapi-`, `thk_`, `sk-`, `password=`, `Bearer`).

### 3.3 Compaction policy (trigger -> steps -> invariants)

Triggers (settings `memory.compaction`):
- `after_turns` (default 20 assistant turns since last checkpoint),
- `token_budget_pct` of the model window (default 70%),
- `token_budget_tokens` hard cap (default 90,000 estimated),
- explicit `context_compact` tool call.
Estimated tokens: chars/4 heuristic, corrected by provider usage when available
(cheap, no tokenizer dependency).

Algorithm (lossless with respect to the ledger):
1. Collect turns since the last checkpoint; extract durable facts:
   goal changes, decisions with rationale, verified facts with sources, open
   questions, files touched, commands/results, errors.
2. Summarize with the configured summarizer model (through the bridge rotation;
   fallback to deterministic extraction if unavailable or `strategy:
   deterministic`). Output is strict JSON matching the checkpoint schema;
   reject outputs exceeding `summary_max_tokens`.
3. Append the structured summary to `summaries/CP-<session>-<n>.json` and a
   one-line `CP<n>` entry to PROGRESS.md (atomic writes, per-session lock).
4. Rebuild the live context: system prompt + PROGRESS.md digest (Goal, Plan
   status, Decisions, Facts, Open questions, latest checkpoint pointer) + the
   last `keep_turns` turns verbatim + file paths touched. Tool outputs larger
   than `tool_output_cap_bytes` are replaced by a digest line with a
   `memory_search` pointer.
5. Verify invariants before handing the new context back:
   - every decision id and open-question id from the checkpoint exists in
     PROGRESS.md or the checkpoint JSON,
   - no secret patterns,
   - summary within budget,
   - last `keep_turns` turns retained verbatim.
   On failure: keep the old context, log, and surface a warning to the agent
   ("compaction rejected; do not lose the following items").
6. Emit metrics: tokens before/after, turns dropped, bytes removed, checkpoint id.

Losslessness guarantee: anything removed from live context is retrievable by id
from PROGRESS.md or the checkpoint JSON, and `memory_search` searches both.

### 3.4 System prompt additions (steering)

Add a compact, non-brittle block (Anthropic's "right altitude" guidance):

- "At session start, read `.omega/progress/PROGRESS-<session>.md`; treat it as
  your memory. If it is missing, create it."
- "After a milestone, a decision, a failed approach, or a verified fact worth
  reusing, append a one-line entry with an id."
- "Before summarising or when told the context is near its budget, call
  `context_compact`; never delete decisions, open questions, errors, or goal
  changes when doing so."
- "When you need something removed from the window earlier, use
  `memory_search` instead of re-reading large files."
Keep the block ≤ 200 tokens and include it only when the memory tools are
enabled (no behaviour change when disabled).

### 3.5 MCP tools (fast, multithreaded, safe)

| Tool | Purpose |
|---|---|
| `progress_read` | return the ledger (optionally a section) + digest |
| `progress_append` | append entries to a section (ids auto-assigned, redacted) |
| `progress_update` | in-place update of Goal/Plan/Decisions/Facts/Questions |
| `context_compact` | run the compaction algorithm, return the new context digest + metrics |
| `memory_search` | substring/regex search across PROGRESS + checkpoint JSONs, returns id + snippet |
| `context_status` | estimated tokens, turn count, next compaction trigger |

Implementation notes: per-session RWMutex, atomic temp+rename writes (existing
`atomicWrite` pattern), size caps (ledger 1 MiB, checkpoint 256 KiB, search
results 8 KiB), goroutine-safe, no global lock on the hot path; the server is
already concurrent, so tools run in parallel except writes to the same session.

## 4. Settings (new `memory` section)

```json
{
  "memory": {
    "enabled": true,
    "dir": "<workspace>/.omega",        // default; override allowed
    "compaction": {
      "after_turns": 20,
      "token_budget_pct": 70,
      "token_budget_tokens": 90000,
      "keep_turns": 5,
      "tool_output_cap_bytes": 8192,
      "strategy": "model",               // model | deterministic
      "model": ""                        // empty = first free model via bridge
    },
    "redact": true
  }
}
```
Env overrides: `OMEGA_MEMORY_ENABLED`, `OMEGA_MEMORY_DIR`,
`OMEGA_MEMORY_COMPACT_AFTER_TURNS`, `OMEGA_MEMORY_COMPACT_TOKENS`,
`OMEGA_MEMORY_KEEP_TURNS`, `OMEGA_MEMORY_TOOL_CAP`, `OMEGA_MEMORY_STRATEGY`.
Live reload applies to a running server.

## 5. Step-by-step implementation plan (documented, in order)

1. Settings: add `Memory` section (defaults, env, validation, live reload).
2. `internal/memory` package:
   a. paths/uniqueness (workspace discovery, `.omega/.gitignore`, index.json,
      per-session file naming);
   b. ledger model + parser/serializer with stable ids and atomic writes;
   c. redaction utility (shared with logging);
   d. checkpoint JSON schema + writer;
   e. compactor: triggers, extraction, model summarizer call (bridge client),
      deterministic fallback, invariant verification, metrics;
   f. search (bounded, case-insensitive, regex-safe).
3. MCP wiring: register the six tools in `internal/mcp` (and reuse the same
   handlers in the bridge MCP server); tool descriptions must state the
   read/append/compact discipline so models use them correctly.
4. System prompt: inject the memory block only when enabled; keep ≤200 tokens.
5. Bridge/agent integration: compactor summarizer uses the bridge rotation with
   free-model preference and tier eligibility; no paid model unless allowed.
6. Tests: id staleness/loss invariants, concurrent appends (race), idempotent
   compaction, redaction, size caps, cross-platform paths, disabled-mode no-op,
   trigger math (turns/tokens), retrieval after compaction (search finds dropped
   content).
7. Docs: this file, AGENTS.md section, settings reference, and
   docs/IMPLEMENTATION-LOG.md entries for each step.

## 6. Risks / edge cases

- Over-aggressive compaction losing subtle context: mitigated by append-only
  ledger + retrieval + `keep_turns` + invariant checks; tune on real traces
  (maximize recall first, then precision, per Anthropic).
- Summarizer model unavailable or rate-limited: deterministic extractor keeps
  decisions/errors/files; never blocks the turn.
- Concurrent sessions in one workspace: per-session files + index; per-session
  locks; no cross-session writes.
- Secrets: redaction is mandatory; ledger/checkpoints are 0600 and the directory
  git-ignored by its own `.gitignore`.
- Disk growth: ledger is append-only but one line per event with caps; checkpoints
  capped; optional retention (keep last N checkpoints) as a future knob.
- Windows: `.omega` path resolution via the workspace root; atomic rename uses
  the existing replaceFile implementation; file modes degrade gracefully.
