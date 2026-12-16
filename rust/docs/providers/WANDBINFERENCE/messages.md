# WANDBINFERENCE — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

W&B Inference's messages are documented one status at a time, in support articles,
each of which quotes the message it is about. Six of the seven statuses have a
verbatim message; two of them (`400`/`422`) share one article and quote no body at
all. There are no prose descriptions standing in for a quote except on that one
page, which is unusually clean for this folder set.

Two envelope shapes appear. The support articles quote
`{"error":{"code":403,"message":"Country, region, or territory not supported"}}`
— numeric code. The 2026-12-14 probe of an unauthenticated request returned
`{"error":{"code":"invalid_api_key","message":"Missing bearer authentication in header","type":"invalid_request_error"}}`
— **string** code, plus a `type`. And the 422 article warns that the shape is not
guaranteed either way: "Many responses use an `error` object with a `message`
field (and sometimes `param` or `code`). Some layers return a `detail` field
instead. Read whichever field the response includes before troubleshooting."

That is the practical instruction for a relay: **this provider's error envelope
varies by failure class, so the bridge must not assume one shape.**

## The documented messages

| Status | Message (verbatim) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `Authentication failed` | "your authentication credentials are incorrect, or your Forge team name or project name is incorrect" | 1. "Verify your API key — Check that you're using the correct API key for your account. Regenerate your API key if needed from your CoreWeave Forge settings." 2. "Check your project details — Ensure your Forge team name (organization or username) is correct. Verify that the project name matches an existing project." 3. "Contact support" | `https://docs.coreweave.com/support/inference/articles/api-error-code-401-authentication-failed.md` (fetched 2026-12-14) |
| `401` | `Missing bearer authentication in header` | No credential sent | Send `Authorization: Bearer API_KEY` | probe 2026-12-14, full body `{"error":{"code":"invalid_api_key","message":"Missing bearer authentication in header","type":"invalid_request_error"}}` |
| `402` | `You exceeded your current quota, please check your plan and billing details` | "your organization has used up its Inference allowance or reached its spending cap" | "Check your allowance and usage." / "Activate pay-as-you-go or upgrade your plan." / "Raise your spending cap." | `https://docs.coreweave.com/support/inference/articles/api-error-code-402-you-exceeded-your-cur.md` (fetched 2026-12-14) |
| `403` | `Country, region, or territory not supported` | "Serverless Inference blocked your request because of the location it came from" | "To confirm whether your location is supported, email Support" | `https://docs.coreweave.com/support/inference/articles/api-error-code-403-country-region-or-ter.md` (fetched 2026-12-14) |
| `403` | `The inference gateway is not enabled for your organization` | "your organization doesn't have the inference gateway enabled, which is required to use Serverless Inference" | "Contact your organization administrator" | `https://docs.coreweave.com/support/inference/articles/api-error-code-403-the-inference-gateway.md` (fetched 2026-12-14) |
| `404` | (no verbatim body; "The response body often includes a message such as **"The requested resource was not found"**") | "the server could not find the model or resource you asked for" | "Check the model ID" / "Confirm the base URL" / "Request access to a new model" | `https://docs.coreweave.com/support/inference/articles/api-error-code-404-model-not-found.md` (fetched 2026-12-14) |
| `400` / `422` | (no verbatim body for either) | "Invalid parameters on chat completion requests" | "read the response body before changing your request" | `https://docs.coreweave.com/support/inference/articles/api-error-code-422-invalid-request-parameters.md` (fetched 2026-12-14) |
| `429` | `Concurrency limit reached for requests` | "you're sending too many concurrent requests to the Serverless Inference API" | "Reduce concurrent requests to stay within your current limit" / "Increase your limits" | `https://docs.coreweave.com/support/inference/articles/api-error-code-429-concurrency-limit-rea.md` (fetched 2026-12-14) |
| `500` | `The server had an error while processing your request` | "an internal server error in Serverless Inference" | "Retry after a brief wait." / "Contact support if the error persists" | `https://docs.coreweave.com/support/inference/articles/api-error-code-500-the-server-had-an-err.md` (fetched 2026-12-14) |
| `503` | `The engine is currently overloaded, please try again later` | "the Serverless Inference server is experiencing high traffic and can't process your request" | "Retry after a short delay" / "Spread out requests" | `https://docs.coreweave.com/support/inference/articles/api-error-code-503-the-engine-is-current.md` (fetched 2026-12-14) |

## Published body examples

Two JSON bodies are printed verbatim by the docs:

```json
{
  "error": {
    "code": 403,
    "message": "Country, region, or territory not supported"
  }
}
```

Evidence: `https://docs.coreweave.com/support/inference/articles/api-error-code-403-country-region-or-ter.md`
(fetched 2026-12-14).

The `400`/`422` article's shape guidance, verbatim: "Many responses use an `error`
object with a `message` field (and sometimes `param` or `code`). Some layers
return a `detail` field instead. Read whichever field the response includes before
troubleshooting."

## The four `400`/`422` causes, with their named parameters

The one article that covers both statuses lists the causes and, for two of them,
the parameter that produces them:

- "**Unsupported parameter for the model**: Some parameters (such as
  `frequency_penalty`, `logprobs`, or `response_format`) are not supported by all
  models. Passing an unsupported parameter can return **400** or **422**."
- "**Parameter value out of range**: Values like `temperature` must fall within a
  valid range for the model (often **0–2**). Out-of-range values are often rejected
  with **HTTP 400** and an `error.message` that names the parameter."
- "**Malformed `messages` payload**: The `messages` field must be a list of message
  objects. Wrong types or invalid structure typically return **HTTP 400** with a
  validation message in the response body."
- "**Invalid `response_format` or other structured-output settings**: Requesting a
  format the model does not support can return an error response."

Evidence: same article.

**A behaviour that hides typos:** the chat-completions reference says "Not every
model supports every parameter. The endpoint ignores parameters that it doesn't
recognize instead of returning an error, so check parameter names for typos." So an
unrecognised parameter produces no message at all — the opposite of the article's
"unsupported parameter" case. The two statements are about different things (a
parameter the model declares unsupported versus one the endpoint does not know),
but a caller cannot tell them apart from the response. Evidence:
`https://docs.coreweave.com/products/inference/serverless/api-reference/chat-completions.md`
(fetched 2026-12-14).

## Probe-captured body (2026-12-14, this workspace, no key)

`POST https://api.inference.wandb.ai/v1/chat/completions`, no `Authorization`
header:

```json
{"error":{"code":"invalid_api_key","message":"Missing bearer authentication in header","type":"invalid_request_error"}}
```

`GET https://api.inference.wandb.ai/v1/models` returns the same 401, 119 bytes.
The catalog is not public.

## Not established

- **A verbatim body for `400`, `422`, `404`, `429`, `402` and `500`.** Only the
  messages are quoted in each article; the `400`/`422` article quotes none. Checked:
  all seven support articles at
  `https://docs.coreweave.com/support/inference/`.
- **The exact wording of the `404` body.** "The response body **often includes a
  message such as**" — the word "often" means it is not guaranteed. Checked: the
  404 article.
- **The `type` and `code` values for most statuses.** Only the probe's 401 carries
  both, and the 403 example carries a numeric `code`. Checked: the articles and
  the probe.
- **Any in-stream error message.** Nothing is documented about a failure after the
  first chunk. Checked:
  `https://docs.coreweave.com/products/inference/serverless/response-settings/streaming.md`.
- **Any rate-limit response header — `Retry-After`, `X-RateLimit-*`, or
  equivalent.** None is named. Checked: the 429 article and the usage-limits page.
- **Whether a provider-side error passes through with its own body.** CoreWeave
  hosts the models directly ("models hosted and served directly by CoreWeave"), so
  no passthrough case is described. Checked: the privacy-and-security page and the
  error articles.
- **A live capture of any limited-path message.** Every 2026-12-14 probe was
  unauthenticated and answered 401. Checked: the probe above.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.