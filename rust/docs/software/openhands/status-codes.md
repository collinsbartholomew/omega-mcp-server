# OpenHands — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** OpenHands is now a **server + agent** split, so three status
surfaces are recorded separately:

1. **The agent server's HTTP statuses** — `OpenHands/legacy` `openhands/app_server/**`
   (a FastAPI app, with named exception classes in `errors.py`). These are the statuses the
   product itself serves.
2. **The conversation execution status** — `ConversationExecutionStatus` in
   `OpenHands/software-agent-sdk`, which is the state machine a caller must read.
3. **The provider HTTP statuses the SDK classifies** — what the agent retries and what it
   maps to typed exceptions.

The `rust/configs/software.40-sources.md` row (V1 env-var config, `~/.openhands`) refers to
the classic Python agent, which the OpenHands org has since moved out of
`All-Hands-AI/OpenHands` into `OpenHands/legacy` — see the divergence notes.

## Agent server HTTP statuses

Named exception classes first (all extend FastAPI `HTTPException`):

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `OpenHandsError` (default **500**) | General error | Error | Read `detail` | `openhands/app_server/errors.py:5-17` |
| `AuthError` (default **401**) | Authentication failure | Error | Re-authenticate | `openhands/app_server/errors.py:20-27` |
| `PermissionsError` (default **403**) | Permission failure | Error | Fix permissions | `openhands/app_server/errors.py:30-36` |
| `SandboxError` (inherits 500) | Sandbox failure | Error | Inspect | `openhands/app_server/errors.py:39-40` |
| `SandboxDeleteRetryError` (default **503**) | "The sandbox exists but its delete could not complete and was kept for retry" — raised by `delete_sandbox` when the runtime `/stop` or lookup hits a transient failure. "**503 (vs 404)** so a client distinguishes 'still here, try again' from 'not found' and keeps retrying." Archiving never raises — it returns `False` from `archive_conversation_workspace` to signal a REQUIRED capture should block | Error | Keep retrying the delete; do not treat as gone | `openhands/app_server/errors.py:43-63` |

Route-level statuses:

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` `X-Session-API-Key header is required` | Missing session key | Error | Send the header | `openhands/app_server/sandbox/session_auth.py:51-55` |
| `401` `Invalid session API key` | Key not found | Error | Fix the key | `openhands/app_server/sandbox/session_auth.py:67-70` |
| `401` `Sandbox is not running` | **A valid key for a non-RUNNING sandbox is deliberately rejected** — "This prevents leaked keys from being used to access user secrets after a sandbox has been paused, stopped, or deleted" | Error | Resume the sandbox; never retry the same key | `openhands/app_server/sandbox/session_auth.py:71-82` |
| `401` `Sandbox had no user specified` | SAAS mode with a sandbox lacking an owner | Error | Fix the sandbox record | `openhands/app_server/sandbox/session_auth.py:84-93` |
| `401` `Sandbox had no user specified` | Same text on the webhook auth path | Error | Same | `openhands/app_server/event_callback/webhook_router.py:302-304` |
| `401` `Cannot determine authenticated user` | Ownership check without a resolvable user | Error | Authenticate | `openhands/app_server/sandbox/session_auth.py:125-129` |
| `403` `Session API key does not belong to the authenticated user` | Key valid but owned by another user | Error | Use your own key | `openhands/app_server/sandbox/session_auth.py:135-141` |
| `404` `Conversation <id> not found` | Unknown conversation id | Error | Fix the id | `openhands/app_server/app_conversation/app_conversation_router.py:497-499, 160-163` |
| `404` `Sandbox not found for conversation <id>` | Conversation exists but its sandbox is gone | Error | Recreate | `openhands/app_server/app_conversation/app_conversation_router.py:501-504` |
| `404` | Multiple 404 sites in the conversation router (lines 160, 168, 177, 193, 205, 652, 659) | Error | Per-route detail text | `openhands/app_server/app_conversation/app_conversation_router.py` |
| `400` `Too many ids requested. Maximum is 99.` | Batch conversation lookup with ≥ 100 ids | Error | Batch fewer | `openhands/app_server/app_conversation/app_conversation_router.py:337-342` |
| `400` `Invalid UUID format for ids: [<ids>]` | Non-UUID id strings | Error | Fix the ids | `openhands/app_server/app_conversation/app_conversation_router.py:350-356` |
| `400` `Provider <provider> doesn't support installations` | Git provider without installation support | Error | Change provider | `openhands/app_server/git/git_router.py:93-96` |
| `400` `sort_order is not supported when listing user repositories. It will be supported after API refactoring.` | Unsupported sort on the repo list | Error | Drop `sort_order` | `openhands/app_server/git/git_router.py:179-181` |
| `410 Gone` `Conversation is archived. The sandbox no longer exists.` | `sandbox.status == MISSING` | Error | Do not retry; the conversation is archived | `openhands/app_server/app_conversation/app_conversation_router.py:510-514` |
| `503` `Sandbox is in an error state and cannot accept messages.` | `sandbox.status == ERROR` | Error | Resume/repair the sandbox | `openhands/app_server/app_conversation/app_conversation_router.py:516-520` |
| `503` `No agent server URL found for sandbox.` | `exposed_urls` empty | Error | Fix the sandbox config | `openhands/app_server/app_conversation/app_conversation_router.py:534-538` |
| `503` `Agent server URL not found in sandbox.` | `exposed_urls` has no `AGENT_SERVER` entry | Error | Same | `openhands/app_server/app_conversation/app_conversation_router.py:540-547` |
| `409` `Sandbox is <STATUS>. Use POST /api/v1/sandboxes/<id>/resume to resume it first.` | Sandbox exists but is not `RUNNING` (PAUSED, STARTING, STOPPING, …) | Error | Resume first, then re-send | `openhands/app_server/app_conversation/app_conversation_router.py:522-530` |
| `409` `Sandbox is paused; resume it before switching profiles.` | Profile switch while paused | Error | Resume first | `openhands/app_server/app_conversation/app_conversation_router.py:716-719` |
| `409` `Sandbox is paused; resume it before switching models.` | Model switch while paused | Error | Resume first | `openhands/app_server/app_conversation/app_conversation_router.py:821-824` |
| `409` `Sandbox is paused; resume it before reading git state.` | Git read while paused | Error | Resume first | `openhands/app_server/app_conversation/app_conversation_router.py:1252-1255` |
| `502` `Agent server error: <upstream status>` | The agent server returned non-2xx when receiving the message | Error | Read the upstream status in the detail | `openhands/app_server/app_conversation/app_conversation_router.py:573-580, 758-760` |
| `502` `Failed to reach agent server.` | `httpx.RequestError` reaching the agent server | Error | Retry later | `openhands/app_server/app_conversation/app_conversation_router.py:581-586, 761-766` |
| `429` `Too many pending messages. Maximum 10 messages per conversation.` | More than 10 queued messages on one conversation | Error | Wait for the queue to drain | `openhands/app_server/pending_messages/pending_message_router.py:89-91` |
| `429` `{"message":"Too many requests"}` + `Retry-After: 1` | `RateLimitMiddleware` in-memory limiter (2 requests / 1 s per client host by default) | Error | Back off 1 s | `openhands/app_server/middleware.py:127-131` |

## Conversation execution status (`ConversationExecutionStatus`)

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `idle` | Conversation is ready to receive tasks | Info | **Not terminal** — "the initial state of a conversation before any run has started. Including IDLE would cause false positives when the WebSocket delivers the initial state update during connection" | `openhands-sdk/openhands/sdk/conversation/state.py:56-58, 66-71` |
| `running` | Actively processing | Info | Wait | `openhands-sdk/openhands/sdk/conversation/state.py:59` |
| `paused` | Execution paused by the user | Info | Resume to continue | `openhands-sdk/openhands/sdk/conversation/state.py:60` |
| `waiting_for_confirmation` | Waiting for user confirmation | Info | Approve/reject to continue | `openhands-sdk/openhands/sdk/conversation/state.py:61-62` |
| `finished` | Current task completed | Info | Terminal | `openhands-sdk/openhands/sdk/conversation/state.py:63` |
| `error` | Encountered an error ("optional for future use") | Error | Terminal | `openhands-sdk/openhands/sdk/conversation/state.py:64` |
| `stuck` | Stuck in a loop or unable to proceed | Error | Terminal | `openhands-sdk/openhands/sdk/conversation/state.py:65` |
| `deleting` | Being deleted | Info | "only ever set on the webhook payload, never on the state, so it gets no special case" | `openhands-sdk/openhands/sdk/conversation/state.py:66, 92-96` |
| `InvalidExecutionStatusTransitionError` | Raised by `ConversationState.transition` for a move the table does not allow; message is `execution_status cannot move from <current> to <target> (<reason>)` | Error | Respect the transition table | `openhands-sdk/openhands/sdk/conversation/state.py:99-116` |
| unreachable moves | `PAUSED → STUCK` and `FINISHED → STUCK` are rejected; `ERROR → IDLE` is rejected | Error | Note the asymmetric transition table | `openhands-sdk/openhands/sdk/conversation/state.py:86-110` |

### Sandbox status (drives the HTTP status above)

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `STARTING` | Sandbox is starting | Info | Wait; message sends get 409 | `openhands/app_server/sandbox/sandbox_models.py:10` |
| `RUNNING` | Running — the only status that accepts messages and validates session keys | Info | Proceed | `openhands/app_server/sandbox/sandbox_models.py:11` |
| `PAUSED` | Paused | Info | Resume first | `openhands/app_server/sandbox/sandbox_models.py:12` |
| `ERROR` | Error state | Error | Repair | `openhands/app_server/sandbox/sandbox_models.py:13` |
| `MISSING` | "Missing - possibly deleted" | Error | Archived → 410 | `openhands/app_server/sandbox/sandbox_models.py:14-15` |

## Provider statuses the SDK classifies as a client

`classifyGoogleError`-style logic in
`openhands-sdk/openhands/sdk/llm/exceptions/classifier.py` + `mapping.py`:

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `408`, `409`, `429`, and any `500–599` | "Match provider HTTP failures eligible for retry and model fallback" (`is_transient_http_error`) | Warning | Retry with backoff | `openhands-sdk/openhands/sdk/llm/exceptions/classifier.py:221-229` |
| `200–299` with `Unable to get json response - …` + `Original Response:` | LiteLLM wraps an invalid provider HTTP body as `APIError` **even for HTTP 200**; this is treated as transient | Warning | Retry | `openhands-sdk/openhands/sdk/llm/exceptions/classifier.py:224-229` |
| `401` / `403` | Auth-like errors → `LLMAuthenticationError`. Trusted when the typed exception is `AuthenticationError`/`PermissionDeniedError`; otherwise matched by the text patterns `invalid api key`, `unauthorized`, `missing api key`, `invalid authentication`, `access denied`, or the substrings `status 401` / `status 403` | Error | Refresh the key | `openhands-sdk/openhands/sdk/llm/exceptions/classifier.py:185-199`; mapped at `mapping.py:44-45` |
| `400` | `LLMBadRequestError` (generic client-side 4xx) | Error | Change the request | `openhands-sdk/openhands/sdk/llm/exceptions/mapping.py:66-72` |
| `400` | `LLMContentPolicyViolationError` — "Provider blocked the request/response via its content filter… Deterministic in (messages, model): a bare retry trips the same filter, so recovery requires changing the request, not re-sending it." Subclasses `LLMBadRequestError` for back-compat | Error | Change the request | `openhands-sdk/openhands/sdk/llm/exceptions/classifier.py:209-219`; `types.py:126-139` |
| `400` | `LLMContextWindowExceedError` — context-window patterns (`contextwindowexceedederror`, `prompt is too long`, `input length and \`max_tokens\` exceed context limit`, `please reduce the length of`, `exceeds the available context size`, `context length exceeded`, `input exceeds the context window`, `context window exceeds limit` [Minimax]) | Error | Condense the history | `openhands-sdk/openhands/sdk/llm/exceptions/classifier.py:29-38, 111-125` |
| `400` | Vertex AI prompt-cache-too-small (`minimum token count to start caching`, currently 4096 tokens) → the SDK retries **without** prompt-caching markers | Warning | Drop the cache markers | `openhands-sdk/openhands/sdk/llm/exceptions/classifier.py:141-152` |
| `400` | `LLMMalformedConversationHistoryError` — malformed tool-use/tool-result history patterns (Anthropic `tool_use` ids without `tool_result`, Moonshot/Kimi `must be followed by tool messages responding to each 'tool_call_id'`, OpenAI `messages with role 'tool' must be a response to a preceding message with 'tool_calls'`, `failed to parse tool call arguments as json`, and four more) | Error | Condense/repair history | `openhands-sdk/openhands/sdk/llm/exceptions/classifier.py:41-64, 128-139` |
| `429` | `LLMRateLimitError` on a LiteLLM `RateLimitError` | Warning | Retry with backoff | `openhands-sdk/openhands/sdk/llm/exceptions/mapping.py:47-48`; `types.py:141-` |
| `429` with `budget_exceeded` / `budget has been exceeded` | `is_budget_exceededError` — "Recognize explicit budget denials before or after SDK error mapping". A budget denial **stops model fallback** | Error | Do not fall back; raise the budget | `openhands-sdk/openhands/sdk/llm/exceptions/classifier.py:193-207, 82-85` |
| `429` with `usage_limit_reached` / `insufficient_quota` | `is_quota_exhaustion_error` — "Deterministic 'you have exhausted your allowance' outcomes. Unlike a transient 429, these will NOT recover by retrying… so retrying only burns backoff time. Callers use this to skip retries; budget denials also stop model fallback" | Error | Skip retries entirely | `openhands-sdk/openhands/sdk/llm/exceptions/classifier.py:79-84, 209-218` |
| timeout | `LLMTimeoutError` from a LiteLLM `Timeout` | Error | Retry with backoff | `openhands-sdk/openhands/sdk/llm/exceptions/mapping.py:50-51` |
| connectivity / `503` / `500` | `LLMServiceUnavailableError` from `APIConnectionError`, `ServiceUnavailableError` or `InternalServerError` | Error | Retry with backoff | `openhands-sdk/openhands/sdk/llm/exceptions/mapping.py:54-59` |
| any | `map_provider_exception` returns the **original** exception when no mapping applies | Error | Handle generically | `openhands-sdk/openhands/sdk/llm/exceptions/mapping.py:73-74` |

### Typed exception messages (SDK `types.py`)

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `LLMMalformedActionError` | default `Malformed response` | Error | Repair the response | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:8-11` |
| `LLMNoActionError` | default `Agent must return an action` | Error | Re-prompt | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:14-17` |
| `LLMResponseError` | default `Failed to retrieve action from LLM response` | Error | Inspect | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:20-24` |
| `LLMNoResponseError` | default `LLM did not return a response. This is only seen in Gemini models so far.` | Error | Change model | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:45-51` |
| `LLMContextWindowExceedError` | default `Conversation history longer than LLM context window limit. Consider enabling a condenser or shortening inputs.` | Error | Condense | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:54-60` |
| `LLMMalformedConversationHistoryError` | default `Conversation history produced an invalid LLM request. Consider retrying with condensed history and investigating the event stream.` | Error | Condense | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:63-70` |
| `LLMContextWindowTooSmallError` | long message naming `ALLOW_SHORT_CONTEXT_WINDOWS=true` and the local-LLM doc URL | Error | Increase the window | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:73-101` |
| `LLMAuthenticationError` | default `Invalid or missing API credentials` | Error | Fix the key | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:104-107` |
| `LLMRateLimitError` | default `Rate limit exceeded` | Warning | Back off | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:110-112` |
| `LLMTimeoutError` | default `LLM request timed out` | Error | Retry | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:115-117` |
| `LLMServiceUnavailableError` | default `LLM service unavailable` | Error | Retry | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:120-122` |
| `LLMBadRequestError` | default `Bad request to LLM provider` | Error | Change the request | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:125-127` |
| `LLMContentPolicyViolationError` | default `Output blocked by content filtering policy` | Error | Change the request | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:133-136` |
| `UserCancelledError` | default `User cancelled the request` | Info | Stop | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:143-145` |
| `OperationCancelled` | default `Operation was cancelled` | Info | Stop | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:148-150` |

## Not established

- The portions of `rust/configs/software.40-sources.md` row 16 that describe the classic V1
  agent (`.env.sample` with `LLM_API_KEY`/`LLM_MODEL`/`OH_PERSISTENCE_DIR`, `config/defaults.json`
  version pins, `docs/usage/advanced/configuration-options.mdx`) are **no longer at that
  location**: `All-Hands-AI/OpenHands` (== `OpenHands/OpenHands`) is now the Agent Canvas
  frontend whose `.env.sample` is `VITE_*`-only, and the Python agent code was moved to
  `OpenHands/legacy` (which now holds only `app_server`/`core`) and
  `OpenHands/software-agent-sdk`. The env-var names still appear in
  `software-agent-sdk/README.md:60` (`api_key=os.getenv("LLM_API_KEY")`) and in
  `openhands-sdk/AGENTS.md:171`, but the env-config surface itself was not read.
- `OpenHands/OpenHands` (the canvas) HTTP statuses: only its `docs/SELF_HOSTING.md` was
  read, which documents behaviour but no status table.
- The classic V0 `config.toml` `[llm]` shape: archived, not read.
- `enterprise/` and `automation/` status codes: not read.