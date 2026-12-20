# PROVIDER-STATUS-CROSSCHECK — shipped rows vs the provider corpus

**Scope.** The rows shipped in `omega-bridge/src/verdict.rs` (hand-written rows in `build_shipped_rows` plus `AUDITED_FACTS`) against `rust/docs/providers/*/status-codes.md` and, where the wire text is decisive, `messages.md`. 27 family corpora read; one row — or, for families with no rows, the family's generic-fallback behaviour — compared per family.

Findings are defects only, ordered by severity. Rows are identified by symbol (family, status, reason code) and behaviour, not line numbers.

---

## 1. HIGH — ANTHROPIC `org_spend_limit_reached`: the documented workspace spend-cap 400 never matches the row

**Row:** family `anthropic`, 400, message `"reached your specified API usage limits"` → `Clearer::Operator`, `LimitScope::Account`.

**Corpus.** `ANTHROPIC/status-codes.md` documents both forms: *"If the message is `You have reached your specified API usage limits…` (org) or `…workspace API usage limits…` (workspace), raise or remove the spend limit"*. `ANTHROPIC/messages.md` prints both prefixes.

**Defect.** The row's single message substring matches only the org form. The workspace form — *"You have reached your **specified workspace** API usage limits"* — does not contain it ("specified" is followed by "workspace", not "API"). No other row catches it: the family's other row is 429-only, and the family-agnostic rows are 402 and 403-`moderation` only. It falls to the generic table: 400 → `LimitScope::None`, `Clearer::Caller`.

**Impact.** A user-set workspace spend cap — a documented Operator hard block — is relayed as a caller error; the agent is told to fix a well-formed request and resends into the same wall. The operator surface never receives a `blocked` record.

**Fix direction.** Add the workspace substring as a second row, or broaden the matcher to `"api usage limits"`.

---

## 2. HIGH — FIREWORKS: the documented 412 suspended-account hard block has no row; the generic table files it as a caller error

**Corpus.** `FIREWORKS/status-codes.md`: `412` — *"Account is suspended or there's an issue with account status. This error also occurs when attempting to invoke a LoRA model that failed to load."* PERMANENT REJECTION; remedy *"Check account status and billing; for LoRA, verify the upload and compatibility; contact support if persistent."*

**Bridge.** No `fireworks` row exists. Generic table: 412 is not an auth status and not in the scoped statuses, so `limit_scope` → `None`, `generic_clearer` → `Clearer::Caller` ("Everything else is the caller's to fix").

**Impact.** A suspended account is classified `caller_error`, nothing is benched, and no operator record is written; every request to a dead account is told to "fix the payload".

**Note.** The same defect class is already corrected for one family — the `requesty` 412 row (`monthly_spend_limit_reached` → Operator/Account) exists precisely because *"the bare table files as None (caller's to fix): the classification filed an account block under 'the caller's to fix'"*. That row is family-scoped and does not help Fireworks.

**Fix direction.** A `fireworks` 412 row → Operator/Account carrying the corpus's action.

---

## 3. MED-HIGH — COARENA `insufficient_quota`: a documented transient is classified as an operator hard block, with an action the corpus does not document

**Row:** family `coarena`, 429 + header `x-should-retry: false` → `Clearer::Operator`, `LimitScope::Account`, action "top up the quota; the provider marked this answer do-not-retry".

**Corpus.** `COARENA/status-codes.md` lists `insufficient_quota` under **TRANSIENT OVERLOAD** ("retry after the stated wait"). Its own Info column reads *"Error (TRANSIENT OVERLOAD on the UTC day — not retryable today)"*, remedy *"Wait for 00:00 UTC, or ask for a higher daily limit."* The daily allowance "resets at 00:00 UTC" — a window that rolls on its own.

**Defect.** By the table's own discipline — and its own shipped precedent (HMS `daily_quota_exceeded`, ZHIPU 1308/1310, QIANFAN coding-plan quotas: stated window that rolls over → `Time`) — this should be `Clearer::Time` at Account scope. The `x-should-retry: false` marker governs retrying *today*, not who clears the condition. As shipped, a self-clearing condition becomes a permanent hard block, and the operator's action — "top up the quota" — is not a documented remedy (the documented active remedy is "ask for a higher daily limit"; "top up"/"buy credits" is Coarena's *402* remedy).

**Fix direction.** Reclassify to Time/Account honouring the stated daily window, or at minimum replace the action with the corpus's own.

---

## 4. MED-HIGH — HMS `daily_quota_exceeded`: Time is right for the refilling window, but the corpus documents a permanent regime the row never surfaces

**Row:** family `hms`, 429 + code `daily_quota_exceeded` → `Clearer::Time`, `LimitScope::Account`, no action.

**Corpus.** `HMS/status-codes.md`: *"Error (TRANSIENT OVERLOAD on the daily window — **but PERMANENT for a spent free grant**)"*. Remedy: *"On a free account the 100M grant is one-time at sign-up and does not refill, so the refusal only ends when a pass supplies a fresh daily allowance."*

**Defect.** The row carries only the transient half. For a free account with a spent one-time grant, nothing the bridge does clears the refusal — the operator must buy a pass — but the row is Time with no action, so the Operator surface is never engaged. The bench expires after the provider's `Retry-After` (30512 s) and the pair is re-offered against a wall that never opens — an endless known-rejected re-offer cycle.

**Fix direction.** Keep Time for the refilling regime; surface the corpus's free-grant caveat to the operator (escalate after repeated `daily_quota_exceeded` on one account). The corpus's body carries no plan-tier field, so a row cannot split the regimes.

---

## 5. MED — OPENROUTER 403: no row; the generic Operator default files two of the three documented branches as hard blocks

**Corpus.** `OPENROUTER/status-codes.md`: `403` — *"insufficient permissions, guardrail block, or moderation flag"*; remedy *"Branch on `error.metadata.limit_source` / `scope`: a guardrail or workspace budget block waits for `resets_at` and cannot be retried sooner; a guardrail content block needs the prompt rewritten; a permission problem needs a different key."*

**Defect.** No `openrouter` 403 row. The only 403 treatment is the generic default (`Clearer::Operator` unless the message literally contains "moderation"). Two of the three documented branches are misfiled — the budget branch ("waits for `resets_at`") is time-clear and is filed as a hard block; the content branch ("needs the prompt rewritten") is caller-clear and is filed as a hard block. The `moderation` message exception does not reliably catch it: the corpus's `content_policy_violation` description is "flagged by a content filter", which need not contain the word.

**Fix direction.** An `openrouter` 403 row branching on `error.metadata.limit_source` / `error_type`.

---

## 6. MED — VENICE 402: no row; the generic hard-block default carries an action the corpus falsifies

**Corpus.** `VENICE/status-codes.md`: *"`402` on Venice is **not** an insufficient-balance answer. It is an x402 payment **challenge**… the caller is expected to sign a payment and retry the *same* request."* Row Info: *"Error (a payment precondition — **recoverable without an account**)"*.

**Defect.** No `venice` 402 row (the family's only row is the 401 nonce one). The generic 402 row fires → `Clearer::Operator`, action "top up the account or fix the key". The corpus falsifies that: there is no account to top up and no key to fix on the x402 path.

**Fix direction.** A `venice` 402 row carrying the x402 remedy (sign `PAYMENT-SIGNATURE` from the `PAYMENT-REQUIRED` challenge and retry).

---

## 7. LOW-MED — ARK `QuotaExceeded` 429: a documented activation hard block is benched as transient; no row

**Corpus.** `ARK/status-codes.md`: `429` `QuotaExceeded` — *"Your account [%s] has exhausted its free trial quota for the [%s] model."* PERMANENT REJECTION until the model is activated; remedy *"Activate the model service in the console."*

**Defect.** No row for this code (the family's rows cover `ModelNotOpen` 404 and `OperationDenied.ServiceNotOpen` 403 — the same activation class). Generic table: 429 → `Time`/`Model`. The operator never sees "activate the model".

**Fix direction.** An `ark` 429 + `quotaexceeded` row → Operator/Model with the corpus's action. The sibling DASHSCOPE row ("product is not activated" → Operator/Model) is the precedent.

---

## 8. LOW — FIREWORKS 500: a support-required condition is benched as transient

**Corpus.** `FIREWORKS/status-codes.md`: `500` — *"Server-side code bug that is unlikely to resolve on its own… typically requires intervention from the engineering team."* Error (*"PERMANENT from the operator's view — though the retry table marks it transient"*); remedy *"Contact Fireworks support immediately"*. The corpus records both facts and does not resolve the tension.

**Defect.** No `fireworks` row; the generic table files all 5xx as `Time`.

**Fix direction.** None required if the dual reading is accepted; otherwise a `fireworks` 500 escalation note. Weakest finding — reported for completeness.

---

## Notes (corpus silent — noted, not invented)

- **OPENROUTER 400 `token_limit_exceeded` → Operator row:** the corpus describes the condition but documents **no remedy**. The shipped action and Operator clearer come from the audit (the row's comment cites D-018), not the corpus file. Fine to keep; the provenance is the audit.
- **OPENROUTER `in_flight_budget` row** scopes the bench to `Model`; the corpus is silent on scope. The transient verdict is corpus-backed; the scope is not.
- **KIMICODING wire text:** the corpus states *"The page describes messages in prose form and never shows a JSON envelope"*; the nine 429 message substrings cannot be verified against it. The six-quota/three-transient split matches the corpus's explicit split, but the substrings themselves are unestablished.

---

## Coverage — families compared

**Match, no defect:**

- **OPENAI** — `credit_balance_exhausted` / `spend_limit_exceeded` / `organization_usage_limit_exceeded` (429 → Operator): match. The transient pair (`rate_limit_exceeded`, `slow_down`) is left to the generic Time, "which is exactly its verdict".
- **ZHIPU** — all 14 rows match; the corpus's per-code remedies agree with the shipped split.
- **QIANFAN** — all 15 rows match. *Scope observation:* `user_rate_limit_exceeded` (app QPS) is scoped `Model`, but the corpus glosses the limit as "the account's QPS quota is over the limit" — by the CLOUDFLAREGATEWAY under-scoping precedent, a shared limit benched at pair scope leaves every other model hitting the wall. Noted, not classified.
- **KIMICODING** — all 9 rows match the corpus's explicit split.
- **STABILITY** — 403 "flagged by content moderation" → Caller: match.
- **DASHSCOPE / DASHSCOPEINTL** — all 400-class rows match.
- **ARK** — moderation, `OutofContextError`, `ModelNotOpen`/`ServiceNotOpen`, `ModelAccountIpmRateLimitExceeded`: all match. The 429 `QuotaExceeded` gap is finding 7.
- **HUNYUAN**, **CEREBRAS** (413 image count/dimensions → Caller), **TOGETHER** (generic fallback matches; the dedicated-endpoint GPU-quota 429 has no discriminator between an active and a passive remedy, so the generic Time filing is defensible — not flagged), **CLOUDFLAREGATEWAY**, **CLOUDFLAREWORKERS**, **HELICONEGATEWAY**, **TOKENHARBOR**, **LITELLM**, **UPSTAGE**, **SARVAM**, **FEATHERLESS**, **KILOCODE / NANOGPT / AIMLAPI / STEPFUN**.
