<!-- Vendored 2026-12-17 from https://kiro.dev/docs/crew/api as the page's published Markdown twin (.md). sha256 of that Markdown: 4647b29adcd320d25e4160d37d9e2f1aa0d397083a7dade3207674dd7f0164f8 -->

> ## Documentation Index
> Fetch the complete documentation index at: https://kiro.dev/llms.txt
> Use this file to discover all available pages before exploring further.

# Crew API

> Call a Kiro Crew gateway over HTTP to run turns, keep conversations, follow events, answer tool approvals, read Bots, and manage artifacts.

The Crew API is the HTTP API of a Kiro Crew gateway, under `/v1`. It serves OpenAI-style clients, so a script or an OpenAI SDK can run turns through the Responses API shape, keep several turns in one conversation, follow an event stream, and answer the tool approvals those turns wait on. This page is for the machine owner who automates their own Kiro Crew, and for app authors whose app calls it with a grant. The Crew API runs on every gateway, including one started with no dashboard. It does not run background turns, take tools, or accept image or file input.

Cancel, streamed events, tool approvals, Bot goals and reports, artifacts, `Idempotency-Key`, and grant pausing need Kiro Crew 0.15.0 or later.

## Connect a client

1. Make sure the gateway is running. To run one with no dashboard, start it headless; a headless gateway listens on loopback only.

   ```bash
   kirocrew gateway --headless
   ```

2. Get a credential for your client. `--bearer` prints the credential alone instead of a dashboard link. It lasts 20 hours unless you pass `--ttl`.

   ```bash
   kirocrew token --bearer
   ```

3. Send it in the `Authorization: Bearer` header to the Crew API paths under `/v1/`. The base URL is `http://localhost:5476/v1` on the default port. List the models you can run:

   ```bash
   export CREW_TOKEN="$(kirocrew token --bearer)"
   curl -s http://localhost:5476/v1/models -H "Authorization: Bearer $CREW_TOKEN"
   ```

The list holds the agents and Bots you can use. Pass one of their ids as `model` when you run a turn. A missing or expired credential returns `401`; run `kirocrew token --bearer` again.

## Run a turn

`POST /v1/responses` runs one turn and returns a `Response` object when the turn ends. With `"stream": true` it returns Server-Sent Events that end on that same object.

```bash
curl -s http://localhost:5476/v1/responses \
  -H "Authorization: Bearer $CREW_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"model": "<model id>", "input": "Summarize the open pull requests in this repo."}'
```

The reply text is in `output[0].content[0].text`. `output` is empty when the turn produced no text.

With the OpenAI Python SDK, set `base_url` to the gateway and pass the bearer credential as `api_key`. `responses.create` sends the same `POST /v1/responses`, and the SDK's `output_text` holds the reply text.

```python
import os
from openai import OpenAI

client = OpenAI(base_url="http://localhost:5476/v1", api_key=os.environ["CREW_TOKEN"])
response = client.responses.create(
    model="<model id>",
    input="Summarize the open pull requests in this repo.",
)
print(response.output_text)
```

| Field | What it does |
| --- | --- |
| `model` | Required. An id from `GET /v1/models` |
| `input` | Required. A string, or a list of input items with text content |
| `instructions` | Added after the agent's own prompt; it cannot replace it |
| `conversation` | A `conv_` id to continue. Omit it, and omit `previous_response_id`, to start a new conversation |
| `previous_response_id` | Continues the conversation that response ran in, at its end. If you also give `conversation`, both must name the same conversation |
| `stream` | `true` for Server-Sent Events. Default `false` |
| `metadata` | Up to 16 key-value pairs |
| `store` | Only `true` is accepted |

Other fields, such as `temperature`, are accepted, not acted on, and listed back in the `Response`. `background`, `function` and `mcp` tools, and image or file input return `422 capability_unavailable`; any other tool type returns `400 unsupported_tool_type`. A conversation runs one turn at a time; a second turn sent while one runs returns `409 response_in_progress`.

Read a finished turn back with `GET /v1/responses/`. Add `?stream=true` to replay its stream, and `starting_after=<n>` to resume after event number `n`. `GET /v1/responses//input_items` reads the turn's input. A turn is kept for 30 days; a turn in a conversation is kept as long as its conversation.

### Cancel a running turn

To cancel a turn while it runs, you need its id. Run the turn with `"stream": true`, whose first event carries the id, or follow its conversation's event stream, where `turn.started` carries it. A non-streamed request returns the id only when the turn ends, too late to cancel.

`POST /v1/responses//cancel` stops a running turn and returns its `Response`. The status reads `cancelled` when the stop cut the turn short, or the state the turn reached if it ended first. A turn that had already ended returns unchanged, so calling cancel twice is safe. If the turn has not ended within the engine's stop limit (10 seconds unless you set `agent.soft_stop_budget_secs`), the `Response` reads `in_progress`; read the turn again.

A tool approval the turn was waiting on can no longer be answered: it reads `expired` with reason `turn_cancelled`, and its tool does not run.

## Keep a conversation

A conversation holds several turns under one `conv_` id. A turn that continues a conversation is given the conversation's earlier completed turns as context ahead of its input.

| Endpoint | What it does |
| --- | --- |
| `POST /v1/conversations` | Create an empty conversation, with optional `metadata` |
| `GET /v1/conversations` | List your conversations |
| `GET /v1/conversations/` | Read one. `crew.status` reads `running` while a turn runs in it |
| `POST /v1/conversations/` | Replace its `metadata`. The body holds `metadata` and nothing else |
| `DELETE /v1/conversations/` | Delete it and its turns. Returns `409 response_in_progress` while a turn runs |
| `GET /v1/conversations//items` | Read what was said, turn after turn |

Both lists page with `after` (an id from the list), `limit` (1 to 100, default 20), and `order` (`desc`, newest first, by default, or `asc`). A conversation is kept for 30 days after its latest turn ends.

## Follow events

`GET /v1/crew/events` reads one of two event streams, as paged JSON or as Server-Sent Events. Events hold ids and a result word, never message text; read the text from `GET /v1/conversations//items`.

| Stream | How to ask | Event types |
| --- | --- | --- |
| One conversation | `?conversation=conv_...` | `turn.started`, `message.created`, `turn.completed`, `approval.requested`, `approval.decided` |
| The whole instance | No `conversation` | `conversation.created`, `conversation.deleted`, `grant.revoked` |

Each event has a `seq` number. Pass `since=<seq>` to get the events after it, up to `limit` (default 100, at most 1000). Without `since`, the list starts from now and gives the stream's `latest_seq`. Add `wait=<seconds>` (up to 30) to hold the request open until the next event arrives.

To stream instead, send `Accept: text/event-stream`. Each event's `id:` is its `seq`, so a client that reconnects with `Last-Event-ID` resumes where it stopped.

If your cursor can no longer be continued, for example because the oldest kept event is newer than it, the API returns `410 resync_required` with `oldest_seq` and `latest_seq`. A stream sends the same error as an `error` event and closes. Read the current state again (the conversation or the conversation list), then continue from `latest_seq`.

At most 10 waiting requests and open streams run at once. One more returns `429 concurrency_limit`.

## Answer tool approvals

When a Crew API turn needs a tool approval, its conversation's event stream sends `approval.requested`, and `approval.decided` once someone answers or the approval expires. Your client can remind someone to answer without polling.

| Endpoint | What it does |
| --- | --- |
| `GET /v1/crew/approvals` | List the tool approvals of Crew API turns |
| `GET /v1/crew/approvals/` | Read one |
| `POST /v1/crew/owner/approvals//decision` | Answer one with `` or `` |
| `GET /v1/crew/owner/approvals` | List every tool approval on the gateway, including dashboard chats and scheduled jobs |

`GET /v1/crew/approvals` takes `state` (`pending` by default, or `allowed`, `denied`, `expired`), `conversation`, and paging with `after` and `limit` (1 to 100, default 20). Each approval carries its `conversation` and `response` ids, and `answerable_by_you` reads `true` while it is pending. An approval nobody answers expires after `agent.tool_approval_timeout_secs` (600 seconds unless set) with reason `timeout`. Deciding an approval that is no longer pending returns `409 approval_already_resolved`.

```bash
curl -s -X POST http://localhost:5476/v1/crew/owner/approvals/<approval id>/decision \
  -H "Authorization: Bearer $CREW_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"decision": "allow"}'
```

## Read Bots

`GET /v1/crew/bots` lists Bots with their status, `idle` or `busy`. A Bot's `id` is also the `model` value for `POST /v1/responses`.

- `GET /v1/crew/bots//goals` reads a Bot's goals, key results, and readings.
- `GET /v1/crew/bots//reports` lists its saved reports. It pages with `after` and `limit` (1 to 100, default 20). Add `include=content` to get each report's body as a string.

The machine owner can read every Bot. An app with `bots:read` reads only the Bots its grant allows, and the free text in goals it receives is masked.

## Save and manage artifacts

What the Crew API saves is an ordinary artifact in your library, listed in the dashboard like any other.

| Endpoint | What it does | App scope |
| --- | --- | --- |
| `POST /v1/crew/artifacts` | Save an artifact from `name`, `content`, and optional `kind`, `description`, and `tags` | `artifacts:write` |
| `GET /v1/crew/artifacts` | List artifacts | `artifacts:read` |
| `GET /v1/crew/artifacts/` | Read one, with its content | `artifacts:read` |
| `PATCH /v1/crew/artifacts/` | Change it. New content becomes a new version | `artifacts:write` |
| `DELETE /v1/crew/artifacts/` | Delete it with its versions and comments | `artifacts:write` |
| `GET /v1/crew/artifacts//versions` | List its versions | `artifacts:read` |
| `GET /v1/crew/artifacts//comments` | List its comments | `artifacts:read` |
| `POST /v1/crew/artifacts//comments` | Add a comment from `text`, or a reply with `parent_id` | `artifacts:write` |

The machine owner can save `markdown`, `html`, `widget`, `svg`, `json`, and `text` artifacts. An app can save only `text` and `json`, and lists, reads, changes, and comments on only the artifacts it saved. Deleting a published artifact returns `409` and leaves it in place. An app's comments are labeled as from an app, stay on this machine, and are never sent to a chat as your feedback.

## Call from an app

An app reaches the Crew API through a grant: it asks for one, the machine owner approves it, and the owner can pause or revoke it later.

### Authorize an app

An app on the same machine asks for a grant through local authorization, which uses OAuth 2.1 with PKCE. Nothing is granted until the machine owner approves.

1. The app opens `GET /oauth/authorize` with its `client_id`, a loopback `redirect_uri`, a PKCE `code_challenge`, the scopes it needs, and, as repeated `bots` parameters, the Bots it wants to reach. The gateway serves this only to a request made directly from this machine. The app shows a short `user_code` so you can tell its request from others, and asks again until you answer.
2. The machine owner lists waiting requests with `GET /v1/crew/owner/grant-requests` and answers one with `POST /v1/crew/owner/grant-requests//decision`, sending `` or ``. An approval can give fewer scopes (`scopes`) and fewer Bots (`bots`) than requested, never more. A Bot is given only when the approval names it, and `bots:chat` only when `scopes` names it.
3. After an approval, the app's next `GET /oauth/authorize` redirects to its loopback address with a one-time code. The app exchanges the code and its PKCE verifier at `POST /oauth/token` for a 5-minute access token and a refresh token.

The app's name and `client_id` are what the app reported, and nothing verifies them, so check the `user_code` before you approve. Deciding a request that was already decided returns `409 grant_request_already_resolved`.

### Who can call each endpoint

Most endpoints serve the machine owner alone. A Shared Kiro Crew teammate or an app that calls one of them gets `403 owner_only` before anything is read. The endpoints below also serve an app, when its grant holds the scope listed:

| Endpoint | Scope an app needs |
| --- | --- |
| `GET /v1/models`, `GET /v1/crew/info`, `GET /v1/crew/capabilities`, `GET /v1/crew/grant` | Any verified app credential |
| `GET /v1/crew/bots` | `bots:read` or `bots:chat` |
| `GET /v1/crew/bots//goals`, `GET /v1/crew/bots//reports` | `bots:read` |
| The artifact endpoints | `artifacts:read` or `artifacts:write`, as listed in [Save and manage artifacts](#save-and-manage-artifacts) |

An app sees only the Bots its grant allows and only the artifacts it saved. Any other id returns the same `404` as an id that does not exist.

### Pause or resume an app's grant

An app you authorize holds a grant. The machine owner manages grants through the owner endpoints:

| Endpoint | What it does |
| --- | --- |
| `GET /v1/crew/owner/grants` | List grants with their usage |
| `PATCH /v1/crew/owner/grants/` | Pause the grant with ``, or narrow its Bots with `}` |
| `POST /v1/crew/owner/grants//resume` | Resume a paused grant |
| `DELETE /v1/crew/owner/grants/` | Revoke the grant |

While a pause lasts, each request the grant could otherwise reach is refused with `403 grant_paused`, except `GET /v1/crew/grant`, so the app can tell its user why it stopped. Owner-only routes still return `403 owner_only`. Resume it to let the app back in without authorizing it again.

## Retry a request safely

Send an `Idempotency-Key` header on a `POST` so a retry does not run the work twice. The Crew API reads it on these routes:

- `POST /v1/responses`
- `POST /v1/conversations` and `POST /v1/conversations/`
- `POST /v1/crew/artifacts` and `POST /v1/crew/artifacts//comments`

Retry the same request with the same key within 24 hours of the first, and you get the original result again without running the work or spending credits again. A streamed turn replays as its stream events.

- A key is 1 to 255 printable ASCII characters. Any other value returns `400 invalid_request`.
- The same key with a different request returns `422 idempotency_key_reused`.
- While the first request still runs, a retry returns `409 idempotency_key_in_use` with `Retry-After: 1`.
- Only a successful (`2xx`) response is kept. After any other response, the same key runs again.
- A gateway that restarts while the first request runs keeps no record of it, so the key runs again after the restart.

Each caller's keys are separate: a key another app or person sent is new to you.

## Headers and errors

Every response carries `X-Request-Id` and `Crew-API-Version`. Send your own `X-Request-Id` to trace a request. The gateway keeps it only when it is `req_` followed by 1 to 64 letters, digits, `_`, or `-`; otherwise it generates one. Every refusal has the same body:

```json
{
  "error": {
    "type": "invalid_request_error",
    "code": "invalid_request",
    "message": "limit must be 1 to 100",
    "param": null,
    "request_id": "req_..."
  }
}
```

Branch on `error.code`, not on the message.

## Security and trust

- The bearer credential acts as the machine owner. Keep it out of logs and shared files, and mint a short one with `kirocrew token --bearer --ttl 1h` when a client needs it only briefly.
- To reach the gateway from another computer, use the access paths in [Running 24/7](https://kiro.dev/docs/crew/running-24-7.md#remote-host) instead of opening the port.

A Crew API turn's tool calls wait on [tool approvals](#answer-tool-approvals) as a dashboard chat's do. To cut off an app at once, [pause or revoke its grant](#pause-or-resume-an-apps-grant).

## Related documentation

- [CLI reference: `kirocrew gateway`](https://kiro.dev/docs/crew/interfaces/cli-reference.md#kirocrew-gateway)
- [Interfaces](https://kiro.dev/docs/crew/interfaces.md)
- [Bots](https://kiro.dev/docs/crew/bots.md)
- [Apps](https://kiro.dev/docs/crew/apps.md)
- [Security](https://kiro.dev/docs/crew/security.md)
