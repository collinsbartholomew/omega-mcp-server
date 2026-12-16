# BASETEN — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Baseten documents message *shapes* rather than a fixed catalogue: "It can contain
a message string, such as `{"error": "<message>"}`, or a structured error object.
Inspect the message and error code rather than inferring the source from the shape
alone" (`/home/omega/.cache/omega-probe/docs/baseten-errors.md`, "How to read an
inference error"). Every string below is quoted from the docs; nothing is invented.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `404` (custom server, e.g. vLLM) | `{"error": {"code": 404, "message": "The model `my-model` does not exist.", "param": "model"}}` | The request body's `model` field does not match a model the deployment serves. | Set `model` to the `--served-model-name`; list served models via `/v1/models` on the sync endpoint. | `/home/omega/.cache/omega-probe/docs/baseten-errors.md` (HTTP 400, 401, 403, and 404) |
| `413` (async) | `payload size of X bytes exceeds maximum size of Y bytes` | The async payload cap (256 KiB per organisation by default) was exceeded; the message reports both the sent and the allowed size. | Reduce the payload or send a file/URL; contact support to raise the organisation cap (the 100 MB edge limit is fixed). | `/home/omega/.cache/omega-probe/docs/baseten-errors.md` (HTTP 413) |
| `429` (Loops trainer provisioning) | `Could not schedule trainer. Please try again later.` | No eligible GPU capacity was available for the trainer. | Retry later; distinguish an organisation capacity limit before escalating. | `/home/omega/.cache/omega-probe/docs/baseten-errors.md` (429) · `/home/omega/.cache/omega-probe/docs/baseten-errors.md` (Loops capacity and quota errors link) |
| `429` (dedicated, code) | `CAPACITY_EXCEEDED` | Every replica slot was full — load, not a quota. | Retry with exponential backoff; increase max replicas or tune the concurrency target if persistent. | `/home/omega/.cache/omega-probe/docs/baseten-errors.md` (429) |
| `500` (dedicated) | `Internal Server Error (in model/chainlet).` | Your own model code raised an exception during the request. | Read the traceback in the model logs and fix the code; retrying does not help. | `/home/omega/.cache/omega-probe/docs/baseten-errors.md` (500) |
| `500` (dedicated) | `Failed to route request` | Baseten waited for a replica and none became available before the parking timeout (1200 s default) expired — typically a slow cold start after scaling from zero. | Retry with exponential backoff; keep minimum replicas above zero or shorten startup time. | `/home/omega/.cache/omega-probe/docs/baseten-errors.md` (500) |
| `502` (dedicated) | `Error making prediction` | The model container was unreachable: down, restarting, killed (for example `OOMKilled`), or still cold-starting. | Check model logs for `OOMKilled` or restarts; reduce batch/payload size or use a larger instance; retry with backoff if logs are clean (Baseten-side gateway trouble). | `/home/omega/.cache/omega-probe/docs/baseten-errors.md` (502) |
| Async result payload (after a 202/201) | `errors` array in the result payload — empty on success | A failure that happened after Baseten accepted the async request; submission-time errors (invalid request, auth, payload limit, rate limit, unavailable async service) are returned immediately instead. | Read the `errors` array; retry per the async inference retry policy. | `/home/omega/.cache/omega-probe/docs/baseten-errors.md` (Async requests) |
| Async failure status (after attempts exhausted) | `MODEL_PREDICT_TIMEOUT` | The async inference attempt exceeded the 3600 s async predict timeout and the retry policy ran out. | Sent to the webhook; reduce work, optimise the model, or split the job. | `/home/omega/.cache/omega-probe/docs/baseten-lifecycle.md` (Timeouts) |
| Logged event, `499` | `Client closed connection` (recorded in the logs with the request ID) | The client disconnected before the response was written; Baseten cancelled the in-flight work and aborted the engine generation. | No server-side action; investigate client timeouts if the rate is high. | `/home/omega/.cache/omega-probe/docs/baseten-errors.md` (499) |
| Response header on any call | `x-baseten-request-id` | Correlates a failure with Baseten's logs — required when contacting support. | Save it with the model slug, timestamp, status and error body for every failure. | `/home/omega/.cache/omega-probe/docs/baseten-errors.md` (How to read an inference error) |
| Response header on any call | `X-BASETEN-MODEL-PREDICTION-ATTEMPTS` (value `> 1`) | The routing layer retried the request internally with exponential backoff. | Not an error; it explains added latency. | `/home/omega/.cache/omega-probe/docs/baseten-lifecycle.md` (Internal retries) |

## Not established

- **The literal `400`, `401`, `402`, `403`, `429`, `500` (Model API), `503`, `504` and `529` bodies.** The docs describe these statuses in prose without printing their JSON, and no authenticated probe capture is on disk. Checked: `/home/omega/.cache/omega-probe/docs/baseten-errors.md` (whole file), `baseten-lifecycle.md`, `baseten-http.md`, `baseten-limits.md`.
- **Whether the async `errors` array entries carry a status code alongside the text.** Only the field's existence and its empty-on-success behaviour are documented.