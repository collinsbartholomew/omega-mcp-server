# OpenHands — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the literal, verbatim strings OpenHands' own code emits — the
FastAPI `detail=` bodies on its agent-server routes, the SDK exception default messages, the
timeout message template, and the WebSocket/log lines that a caller can pattern-match on.
Two shapes are worth calling out: the `Sandbox is <STATUS>. Use POST …/resume to resume it
first.` template, and the SDK's `LLM <detail> after <seconds>g seconds` timeout template.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 401 | `X-Session-API-Key header is required` | No session key on a sandbox-scoped endpoint | Send the header | `openhands/app_server/sandbox/session_auth.py:52-55` |
| 401 | `Invalid session API key` | Key not found | Fix the key | `openhands/app_server/sandbox/session_auth.py:68-69` |
| 401 | `Sandbox is not running` | Valid key, non-RUNNING sandbox — logged as `Session key rejected for non-running sandbox` with `sandbox_id` and `status` in `extra` | Resume the sandbox | `openhands/app_server/sandbox/session_auth.py:73-82` |
| 401 | `Sandbox had no user specified` | SAAS mode, sandbox without an owner — logged as `Sandbox had no user specified` | Fix the record | `openhands/app_server/sandbox/session_auth.py:86-93`; same text at `openhands/app_server/event_callback/webhook_router.py:302-303` |
| 401 | `Cannot determine authenticated user` | Ownership check without a resolvable user; logged as `Session key user mismatch: sandbox owner=%s, caller=%s` when it is a mismatch | Authenticate | `openhands/app_server/sandbox/session_auth.py:126-129, 136-140` |
| 403 | `Session API key does not belong to the authenticated user` | Valid key owned by someone else | Use your own key | `openhands/app_server/sandbox/session_auth.py:137-138` |
| 404 | `Conversation <id> not found` | Unknown conversation id (templated with the UUID) | Fix the id | `openhands/app_server/app_conversation/app_conversation_router.py:497-499` |
| 404 | `Sandbox not found for conversation <id>` | Conversation exists but its sandbox is gone | Recreate the conversation | `openhands/app_server/app_conversation/app_conversation_router.py:501-504` |
| 410 | `Conversation is archived. The sandbox no longer exists.` | `sandbox.status == MISSING` | Do not retry | `openhands/app_server/app_conversation/app_conversation_router.py:512-513` |
| 503 | `Sandbox is in an error state and cannot accept messages.` | `sandbox.status == ERROR` | Repair the sandbox | `openhands/app_server/app_conversation/app_conversation_router.py:517-518` |
| 503 | `No agent server URL found for sandbox.` | `exposed_urls` empty | Fix the sandbox config | `openhands/app_server/app_conversation/app_conversation_router.py:535-536` |
| 503 | `Agent server URL not found in sandbox.` | No `AGENT_SERVER` entry in `exposed_urls` | Same | `openhands/app_server/app_conversation/app_conversation_router.py:543-545` |
| 409 | `Sandbox is <STATUS>. Use POST /api/v1/sandboxes/<id>/resume to resume it first.` | Sandbox exists but is not `RUNNING`; `<STATUS>` is `sandbox.status.value` (e.g. `PAUSED`, `STARTING`, `STOPPING`) | Resume first, then re-send | `openhands/app_server/app_conversation/app_conversation_router.py:525-529` |
| 409 | `Sandbox is paused; resume it before switching profiles.` | Profile switch while paused | Resume first | `openhands/app_server/app_conversation/app_conversation_router.py:718-719` |
| 409 | `Sandbox is paused; resume it before switching models.` | Model switch while paused | Resume first | `openhands/app_server/app_conversation/app_conversation_router.py:822-823` |
| 409 | `Sandbox is paused; resume it before reading git state.` | Git read while paused | Resume first | `openhands/app_server/app_conversation/app_conversation_router.py:1253-1254` |
| 502 | `Agent server error: <upstream status>` | Agent server returned non-2xx; the **upstream status code is interpolated into the detail** | Read the number | `openhands/app_server/app_conversation/app_conversation_router.py:578-579, 759` |
| 502 | `Failed to reach agent server.` | `httpx.RequestError` reaching the agent server; logged as `Failed to reach agent server` with `stack_info=True` | Retry later | `openhands/app_server/app_conversation/app_conversation_router.py:583-585` |
| 502 | `Failed to reach agent server during switch_llm` | Same, on the model-switch path | Retry later | `openhands/app_server/app_conversation/app_conversation_router.py:762-763` |
| 429 | `Too many pending messages. Maximum 10 messages per conversation.` | More than 10 queued messages on one conversation | Wait for the queue to drain | `openhands/app_server/pending_messages/pending_message_router.py:89-90` |
| 429 | `{"message":"Too many requests"}` + header `Retry-After: 1` | `RateLimitMiddleware` rejected the request | Back off 1 s | `openhands/app_server/middleware.py:127-131` |
| 400 | `Too many ids requested. Maximum is 99.` | Batch conversation lookup with ≥ 100 ids | Batch fewer | `openhands/app_server/app_conversation/app_conversation_router.py:340-341` |
| 400 | `Invalid UUID format for ids: [<ids>]` | Non-UUID id strings; the invalid ids are listed in the detail | Fix the ids | `openhands/app_server/app_conversation/app_conversation_router.py:354-355` |
| 400 | `Provider <provider> doesn't support installations` | Git provider without installation support | Change provider | `openhands/app_server/git/git_router.py:94-95` |
| 400 | `sort_order is not supported when listing user repositories. It will be supported after API refactoring.` | Unsupported sort on the repo list | Drop `sort_order` | `openhands/app_server/git/git_router.py:179-180` |
| log | `Agent server returned error when sending message: <status> - <text>` | Multi-line exception log (`exception(...)`, `stack_info=True`) on the 502 path | Diagnostic | `openhands/app_server/app_conversation/app_conversation_router.py:574-577` |

## SDK exception default messages (`openhands-sdk/openhands/sdk/llm/exceptions/types.py`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| — | `Malformed response` (`LLMMalformedActionError`) | The action could not be parsed | Repair the response | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:9-10` |
| — | `Agent must return an action` (`LLMNoActionError`) | Model returned no action | Re-prompt | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:15-16` |
| — | `Failed to retrieve action from LLM response` (`LLMResponseError`) | General parse failure | Inspect | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:22-23` |
| — | `LLM did not return a response. This is only seen in Gemini models so far.` (`LLMNoResponseError`) | Empty provider response | Change model | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:47-49` |
| — | `Conversation history longer than LLM context window limit. Consider enabling a condenser or shortening inputs.` (`LLMContextWindowExceedError`) | Context overflow | Condense | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:56-58` |
| — | `Conversation history produced an invalid LLM request. Consider retrying with condensed history and investigating the event stream.` (`LLMMalformedConversationHistoryError`) | Bad tool-use/result history | Condense | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:65-69` |
| — | `The configured model has a context window of <n> tokens, which is below the minimum of 16384 tokens required for OpenHands to function properly.\n\nFor local LLMs (Ollama, LM Studio, etc.), increase the context window.\nFor cloud providers, verify you're using the correct model variant.\n\nFor configuration instructions, see:\n  https://docs.openhands.dev/openhands/usage/llms/local-llms\n\nTo override this check (not recommended), set the environment variable:\n  ALLOW_SHORT_CONTEXT_WINDOWS=true` (`LLMContextWindowTooSmallError`) | `MIN_CONTEXT_WINDOW_TOKENS = 16384` | Increase the window or set the override | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:78-101`; `llm.py:196-201` |
| — | `Invalid or missing API credentials` (`LLMAuthenticationError`) | 401/403-class | Fix the key | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:105-106` |
| — | `Rate limit exceeded` (`LLMRateLimitError`) | 429 | Back off | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:111-112` |
| — | `LLM request timed out` (`LLMTimeoutError`) | Timeout | Retry | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:116-117` |
| — | `LLM service unavailable` (`LLMServiceUnavailableError`) | Connectivity / 503 / 500 | Retry | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:121-122` |
| — | `Bad request to LLM provider` (`LLMBadRequestError`) | 400 | Change the request | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:126-127` |
| — | `Output blocked by content filtering policy` (`LLMContentPolicyViolationError`) | Content filter | Change the request | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:134-135` |
| — | `User cancelled the request` (`UserCancelledError`) | User cancelled | Stop | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:144-145` |
| — | `Operation was cancelled` (`OperationCancelled`) | Cancellation | Stop | `openhands-sdk/openhands/sdk/llm/exceptions/types.py:149-150` |
| timeout | `LLM <detail> after <seconds>g seconds` (`_timeoutError(detail, seconds)`, e.g. `LLM hard timeout after 300 seconds`) | `LiteLLMTimeout` raised by `_async_hard_timeout_decorator` / the attempt loop | Read `detail` (`hard timeout` vs other) | `openhands-sdk/openhands/sdk/llm/llm.py:1287-1293` |
| startup | `LLM ready: model=<model> base_url=<base_url> …` | Info log after the LLM is configured | Diagnostic | `openhands-sdk/openhands/sdk/llm/llm.py:831` |
| persistence | `OH_PERSISTENCE_DIR=<value> is relative; anchoring it to <cwd>. Set an absolute path.` (warning, once per distinct value) | `get_user_persistence_dir` honours a relative `OH_PERSISTENCE_DIR` by anchoring it to the import-time CWD | Use an absolute path | `openhands-sdk/openhands/sdk/utils/path.py:26-33, 45-56` |
| transition | `execution_status cannot move from <current> to <target> (<reason>)` (`InvalidExecutionStatusTransitionError`) | A status move the table rejects | Respect the transition table | `openhands-sdk/openhands/sdk/conversation/state.py:104-116` |

## Not established

- Any UI copy of the Agent Canvas frontend (`OpenHands/OpenHands` `src/renderer/**`) was not
  read.
- The classic V1 agent's (moved to `OpenHands/legacy`, now trimmed to `app_server`/`core`)
  console messages, including `Agent terminated with...`-style logs, are no longer in that
  repo's tree and were not read.
- The `qwen-code`-style `--verbose` / debug-log strings: none found.