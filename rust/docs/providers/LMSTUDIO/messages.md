# LMSTUDIO — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**No message text is published anywhere by LM Studio.** The captured developer
docs contain parameter lists, endpoint inventories, model-lifecycle prose and
the authentication tour — and not one error string, response shape on failure,
or status-code mapping. This table is therefore empty by the platform's own
choice, and the rows below record what *is* established about request shapes
so the emptiness is precise.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| — | **No error message text is documented.** Not for any status code, not for authentication failure, not for an unknown model. The docs direct runtime inspection instead: "keep a terminal open with `lms log stream` to inspect model input". | The platform's answer to "what went wrong" is its log stream, not an error catalogue. | Use `lms log stream` for diagnosis on a live server; no message-based classification is possible from docs alone. | `https://lmstudio.ai/docs/developer/openai-compat/chat-completions` (fetched 2026-12-13; captured at `/home/omega/.cache/docs/lm-chat.html`; "Tip: keep a terminal open with lms log stream to inspect model input") · absence verified across the full 176-URL docs sitemap (`/home/omega/.cache/docs/lm-docs-sitemap.xml`, re-fetched and identical 2026-12-14) and all eight captured developer pages |

## Not established

- **The `401` body when authentication is enabled** (default off) and the token is wrong or missing. The docs state the requirement ("all requests made through the REST API, Python SDK, or Typescript SDK will need to include a valid API Token") and show the `Authorization: Bearer $LM_API_TOKEN` usage, but never the rejection. Checked: `https://lmstudio.ai/docs/developer/core/authentication` (captured at `/home/omega/.cache/docs/lm-auth.html`).
- **The shape of any model-not-found answer**, on either the OpenAI-compatible `/v1/models` or the native `/api/v1/*` surface. Checked: the captured OpenAI-compat and REST pages (`lm-models.html`, `lm-rest.html`).
- **Streaming error events.** Both the REST API ("Streaming events") and the OpenAI-compatible surface are documented as streaming-capable, but no mid-stream error shape is given. Checked: `lm-rest.html`, `lm-oai-compat.html`, `lm-chat.html`.
- **Any live capture.** No LM Studio server was running on this host (port 1234 refused, no `lms` binary, no state dir — all probed 2026-12-14); every string would be invented, and the folder does not invent.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.