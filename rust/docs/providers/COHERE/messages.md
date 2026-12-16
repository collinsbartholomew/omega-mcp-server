# COHERE — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Cohere's errors page is an "Example error responses" list **per status**, and it
publishes no code, no `type`, and no body envelope. Every row below is a verbatim
message from that page, quoted from `https://docs.cohere.com/v2/reference/errors.md`
(fetched 2026-12-14).

## Messages — `400`

| Status | Message (verbatim) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | `invalid request: list of documents must not be empty` | An empty document list was sent to a RAG-style endpoint. | Supply at least one document. | `https://docs.cohere.com/v2/reference/errors.md` |
| `400` | `invalid request: prompt must be at least 1 token long.` | An empty or whitespace-only prompt. | Send a non-trivial prompt. | same |
| `400` | `too many tokens: total number of tokens in the prompt cannot exceed 4081 - received 4292. Try using a shorter prompt, or enabling prompt truncating.` | The prompt exceeds a hard token ceiling for that model. | Shorten the prompt or enable prompt truncation. | same |
| `400` | `invalid request: valid input_type must be provided with the provided model` | `input_type` is missing or wrong for the model. | Set a valid `input_type`. | same |
| `400` | `system turn must be the first in the list` | A system message is not first. | Reorder the turns. | same |
| `400` | `invalid request: all elements in history must have a message.` | A history entry is empty. | Fill every history entry. | same |
| `400` | `invalid request: message must be at least 1 token long or tool results must be specified.` | An empty message with no tool result. | Supply text or a tool result. | same |
| `400` | `invalid request: query must not be empty or be only whitespace` | An empty rerank/search query. | Send a real query. | same |
| `400` | `invalid request: model 'command-r' is not supported by the generate API` | The model does not serve this endpoint. | Use a model that serves it. | same |
| `400` | `invalid request: cannot specify both frequency_penalty and presence_penalty.` / `invalid request: only one of 'presence_penalty' and 'frequency_penalty' can be specified for this model.` | Two mutually exclusive penalties were set. | Send one or neither. | same |
| `400` | `message must not be empty in a turn` | An empty turn message. | Fill the message. | same |
| `400` | `too many tokens: max tokens must be less than or equal to 4096, the maximum output for this model - received 8192.` | `max_tokens` above the model's maximum output. | Lower `max_tokens` to the model's cap. | same |
| `400` | `invalid request: response_format is not supported with RAG.` | Structured output combined with RAG. | Drop one of the two. | same |
| `400` | `too many tokens: size limit exceeded by 11326 tokens. Try using shorter or fewer inputs, or setting prompt_truncation='AUTO'.` | A size limit exceeded by a named amount. | Shorten inputs or set `prompt_truncation='AUTO'`. | same |
| `400` | `invalid request: number of total max chunks (number of documents * max chunks per doc) must be less than 10000` | A chunk-count ceiling. | Reduce documents or chunks per document. | same |
| `400` | `invalid request: min classes for classify request is 2 - received 0` | A classify request needs at least two classes. | Add classes. | same |
| `400` | `invalid request: Invalid role in chat_history at index 2. Role must be one of the following: User, Chatbot, System, Tool` | A history entry uses a role outside the allowed set. | Use one of the four roles. | same |
| `400` | `invalid request: total number of texts must be at most 96 - received 104` | A batch-size ceiling. | Split the batch. | same |
| `400` | `invalid request: temperature must be between 0 and 1.0 inclusive.` | `temperature` out of range. | Clamp to 0–1. | same |
| `400` | `invalid request: presence_penalty must be between 0 and 1 inclusive.` | Penalty out of range. | Clamp to 0–1. | same |
| `400` | `invalid request: text must be longer than 250 characters` | Input below a minimum length. | Lengthen the text. | same |
| `400` | `invalid request: inputs contains an element that is the empty string at index 0` | An empty element in a batch. | Remove or fill the empty element. | same |
| `400` | `multi step limit reached - set a higher limit` | A multi-step (agentic) step ceiling. | Raise the limit. | same |
| `400` | `invalid request: return_top_n is invalid, value must be between 1 and 4` | A rerank parameter out of range. | Set `return_top_n` between 1 and 4. | same |
| `400` | `invalid request: document at index 0 cannot be empty` | An empty document in a batch. | Fill or remove it. | same |
| `400` | `embedding_types parameter is required` | Missing required parameter. | Add `embedding_types`. | same |
| `400` | `finetuneID is not a valid UUID: ''` | A malformed UUID. | Send a valid UUID. | same |
| `400` | `invalid request: tool names can only contain certain characters (A-Za-z0-9\_) and can't begin with a digit (provided name: 'xyz').` | A tool name violates the naming rule. | Rename the tool. | same |
| `400` | `invalid json syntax: invalid character '\a' in string literal` | The body is not valid JSON. | Fix the JSON. | same |
| `400` | `invalid request: RAG is not supported for this model.` | RAG on a non-RAG model. | Use a RAG-capable model. | same |
| `400` | `tool call id not found in previous tool calls` | A tool result references an unknown tool call. | Send the matching tool call first. | same |
| `400` | `invalid request: each unique label must have at least 2 examples. Not enough examples for: awr_report, create_user, tablespace_usage` | A classify dataset lacks examples per label — and **the message names the offending labels**. | Add examples for the named labels. | same |
| `400` | `invalid request: multi step is not supported by the provided model: command.` | Multi-step on an unsupported model. | Use a supporting model. | same |
| `400` | `invalid request: invalid API version was passed in, for more information please refer to [https://docs.cohere.com/versioning-reference](https://docs.cohere.com/versioning-reference)` | A wrong API version. | Use a documented version. | same |
| `400` | `document does not have a 'snippet' or a 'text' field that can be used for chunking and reranking` | A document lacking the required field. | Add `snippet` or `text`. | same |
| `400` | `finetuned model with name xyz is not ready for serving` | A fine-tuned model still training. | Wait for it to be ready. | same |
| `400` | `invalid request: required 'text' param is missing or empty.` | A missing required parameter. | Supply it. | same |
| `400` | `invalid request: rank_fields cannot be empty, it must either contain at least one field or be omitted` | A rerank field list is empty. | Fill or omit it. | same |
| `400` | `schema must be an object` | A structured-output schema of the wrong type. | Send an object schema. | same |
| `400` | `a model parameter is required for this endpoint.` | Missing `model`. | Add `model`. | same |
| `400` | `cannot have duplicate tool ids` | Duplicate tool ids in one request. | De-duplicate. | same |
| `400` | `too many tokens: multi-hop prompt is too long even after truncation` | A multi-hop prompt that cannot be truncated enough. | Shorten the source material. | same |
| `400` | `connectors failed with continue on failure disabled: connector xyz failed with message 'failed to get auth token: user is not authenticated for connector xyz'` | A connector failed and failure was not tolerated. | Fix the connector auth or tolerate failure. | same |
| `400` | `invalid request: the 'tool_1' tool must have at least a description, input, or output.` | An under-specified tool. | Add a description, input or output. | same |
| `400` | `tool call id must be provided with tool message` | A tool message without its id. | Supply the id. | same |
| `400` | `invalid request: images must be used with input_type=image` | Images sent with the wrong `input_type`. | Set `input_type=image`. | same |
| `400` | `invalid request: format must be one of 'paragraph', or 'bullets'.` | An out-of-enum format value. | Use `paragraph` or `bullets`. | same |
| `400` | `invalid request: finetuned model is not compatible with RAG functionality` | A fine-tuned model used with RAG. | Use a compatible model. | same |
| `400` | `required field name not found in properties` | A schema property is malformed. | Fix the schema. | same |
| `400` | `property title must have a type` | A schema property missing a type. | Add the type. | same |
| `400` | `tool call must be of type function` | A tool call of the wrong type. | Use `function`. | same |
| `400` | `invalid request: length must be one of 'short', 'medium', or 'long'.` | An out-of-enum length. | Use a supported value. | same |
| `400` | `invalid request: duplicate document ID adfasd at index 1 and 0` | Duplicate document ids. | De-duplicate. | same |
| `400` | `too many tokens: minimal context could not be added to prompt (size limit exceeded by 280 tokens)` | Even the minimal context will not fit. | Shorten the input further. | same |
| `400` | `invalid request: raw prompting is not supported with the following parameter(s): connectors, documents, search_queries_only, tools.` | Raw prompting combined with unsupported parameters. | Drop the unsupported parameters. | same |
| `400` | `invalid request: max_tokens can only be 0 if return_likelihoods is set to 'ALL' and prompt is longer than 1 token.` | A zero `max_tokens` without the required conditions. | Set `max_tokens` above 0 or satisfy the conditions. | same |

## Messages — `401`, `402`, `404`, `429`, `499`

| Status | Message (verbatim) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `no api key supplied` | The `Authorization` header is missing. | Send a key. | `https://docs.cohere.com/v2/reference/errors.md` |
| `401` | `invalid api token` | The key is wrong. | Fix the key. | same |
| `401` | `Your API key has expired. Please create a production key at dashboard.cohere.com or reach out to your contact at Cohere to continue usage.` | The key expired — **distinct wording from an invalid key**. | Create a production key; do not merely retry. | same |
| `402` | `Please add or update your payment method at https://dashboard.cohere.com/billing?tab=payment to continue` | No valid payment method. | Add or update it. | same |
| `402` | `Maximum billing reached for this API key as set in your dashboard, please go to https://dashboard.cohere.com/billing?tab=payment to increase your maximum amount to continue using this API key. Your billing capacity will reset at the beginning of next month.` | A **per-key** billing cap is reached, and the message states the reset: "the beginning of next month." | Raise the per-key maximum, or wait for the monthly reset. This is the strongest hint in the folder set that a 402 is time-bound rather than immediate — but still account-scoped for the bridge. | same |
| `404` | `model 'xyz' not found, make sure the correct model ID was used and that you have access to the model.` | An unknown model id — **and it warns about access as well as spelling**. | Use the correct id and confirm access. | same |
| `404` | `404 page not found` | The route is wrong. | Fix the path. | same |
| `404` | `resource not found: no messages found with conversation id models` | A conversation id does not match any messages. | Check the id. | same |
| `404` | `failed to find org by org id` | An unknown organisation id. | Check the id. | same |
| `404` | `connector 'web-search' not found.` | An unknown connector. | Use a known connector. | same |
| `404` | `finetuned model xyz not found` | A fine-tuned model that does not exist. | Use an existing model. | same |
| `404` | `dataset with id texts not found` / `dataset with id my-dataset-id not found` | An unknown dataset id. | Check the id. | same |
| `404` | `connector '' not found.` | An empty connector name. | Supply a name. | same |
| `429` | `You are past the per minute request limit, please wait and try again later.` | The per-minute request rate limit. | Wait and retry. | same |
| `429` | `You are using a Trial key, which is limited to 40 API calls / minute. You can continue to use the Trial key for free or upgrade to a Production key with higher rate limits at 'https://dashboard.cohere.com/api-keys'. Contact us on 'https://discord.gg/XW44jPfYJu' or email us at support@cohere.com with any questions` | The trial-key rate limit — **the message names the number (40 calls/minute) and the upgrade path**. | Wait, or upgrade to a production key. | same |
| `429` | `Please wait and try again later` | A generic rate-limit rejection. | Wait and retry. | same |
| `429` | `trial token rate limit exceeded, limit is 100000 tokens per minute` | The **token** rate limit (as opposed to the request one) — the message names the ceiling. | Slow the token rate; the request rate may be fine. | same |
| `499` | `request cancelled` / `request cancelled by user` | The caller cancelled. | Retry if needed. | same |
| `499` | `streaming error - scroll down for more streaming errors` | A stream failed after cancellation — the only in-stream error hint Cohere documents. | Retry the call. | same |
| `499` | `failed to get rerank inference: request cancelled` | A cancelled rerank call. | Retry. | same |

## Not established

- **The `500` example messages.** The 500 section header exists with no examples block. Checked: `https://docs.cohere.com/v2/reference/errors.md`.
- **Any error-code or `type` field.** Cohere's page has none at all, unlike most providers in this folder set. The same is true of a nested `error` object.
- **Whether a `429` body carries a structured limit field.** Only the free-text message exists.