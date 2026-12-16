# FRIENDLI — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Friendli publishes no error-message catalogue for the Model APIs inference path.
The only machine-readable words it gives anywhere are the *descriptions* it
attaches to the management APIs' statuses, and the model-API rate-limit guide
names exactly one status string. Everything below is quoted from first-party
pages; nothing is reconstructed.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `429` | `429 Too Many Requests` — the only status string the rate-limits guide prints | The requests-per-minute or max-output-tokens limit was exceeded. | Slow down, or raise the tier. The guide's own escape hatch is the rate-limits/quota/tiers help collection. | `https://friendli.ai/docs/guides/model-apis/rate-limits.md` |
| Credit exhausted (status unstated) | `When You Have No Credits` — "Purchase credits ($10 minimum) to continue using the platform." | The prepaid balance ran out and the platform needs a top-up before it will serve again. | Buy credits or enable Auto Recharge ("keeps your prepaid account running without interruption by automatically topping up credits when your balance runs low"). | `https://friendli.ai/docs/guides/suite/credits.md` |
| Rate-limit hint (docs wording) | `Adding credits also unlocks higher rate limits for the Model APIs.` | The tier ladder is spend-driven: the same key answers with a different ceiling after a top-up. | Re-read the limit rather than assuming the old one. | `https://friendli.ai/docs/guides/suite/credits.md` |
| Suspension (status unstated) | `Account Suspension` — a page whose whole subject is why access is restricted and how to resolve a billing- or policy-related suspension | The account is blocked at the platform level, not per model. | Follow the resolution steps; no model answers while it holds. | `https://friendli.ai/docs/guides/suite/account-suspension.md` (index entry, page title "Account Suspension") |
| Billing-route refusal | `organization_permission_denied` | A key whose member role is Editor, Developer or Viewer hit a route that requires `manage_billing`. | Use an Admin key; only team admins can access the Billing page. | `https://friendli.ai/docs/openapi/administration/cost.md` · `https://friendli.ai/docs/openapi/administration/usage.md` (index entries) |
| Promo-code failure | Four named causes: `Expired code`, `Already redeemed`, `Invalid code`, `Limit reached` | A promo code was refused. | Check the four causes in order; the message itself names which applies. | `https://friendli.ai/docs/guides/suite/credits.md` (Redeeming Promo Codes) |
| Model APIs error envelope | Not published — no `error` object schema, no code list | Friendli's Model APIs are documented as OpenAI-compatible, so the body shape is asserted rather than shown. | Treat the body as unverified; see Not established. | `https://friendli.ai/docs/guides/openai-compatibility.md` (base URL + SDK swap only) |
| Management-API error envelope | "the error object with a code and a message" | The Dedicated Endpoints management APIs use a code+message object, and a page exists that lists "Every error code … with its HTTP status and message". | Read the code first; the per-code table could not be captured. | `https://friendli.ai/docs/openapi/dedicated/errors.md` · `https://friendli.ai/docs/openapi/dedicated/error-codes.md` (both pages render empty in the markdown view) |

## Not established

- **Any verbatim error text for the Model APIs inference path.** No example error response, no error-object schema and no code list exists for chat/streaming calls. Checked: `https://friendli.ai/docs/guides/model-apis/rate-limits.md`, `https://friendli.ai/docs/guides/openai-compatibility.md`, `https://friendli.ai/docs/guides/capabilities/streaming.md`, `https://friendli.ai/docs/openapi/model-apis/overview.md` (index entries), and the full `https://friendli.ai/docs/llms.txt` index — there is no Model-APIs error-codes page at all.
- **The Dedicated Endpoints error-code table.** Both `errors.md` and `error-codes.md` return no body through the markdown view and are client-rendered in HTML.
- **Whether a `429` carries a message body or a `Retry-After` header.** Not stated anywhere.
- **No dated probe of an authenticated Friendli call is on disk.** The folder README records the verification as first-party documentation only.