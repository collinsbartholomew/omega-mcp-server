# AWANLLM — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## To be researched

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|

Awan LLM's documentation prints **no error message of any kind**. The entire
published surface is: a Quick Start page with copy-pasteable `requests` examples,
a Docs page listing every sampling parameter with its default, a Pricing page
with the tier table, and a Models page with per-model context and speed. No
error object, no `detail` field, no rate-limit wording, no status string.

The only text the docs attach to a failure mode is prose, and it is about the
model rather than the API:

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| (none) | `NOTE: Some models might not accept system prompts.` | A model-level caveat printed in the chat-completions example, not an API error. | Drop or reword the system message for models that reject it. | `https://www.awanllm.com/docs` · `/home/omega/.cache/omega-probe/docs/awan-quickstart.txt` |
| (none) | `NOTE: Make sure to use the suggested prompt format for each model when using completions.` | The `/v1/completions` endpoint needs the model's own prompt template; the example shows the Llama 3 Instruct format. | Use the per-model prompt format from the Models page. | `https://www.awanllm.com/docs` · `/home/omega/.cache/omega-probe/docs/awan-quickstart.txt` |

Checked and found to contain no error text: `https://www.awanllm.com/docs`,
`https://www.awanllm.com/pricing`, `https://www.awanllm.com/models`, and the
on-disk captures `awan-quickstart.txt`, `awan-models.txt` (empty) and
`awan-pricing.txt` (empty). The API host is unreachable from this machine
(`rust/configs/providers.100.md`: "docs verified; DNS record exists; connection to
API blocked from build host"), and `docs.awanllm.com` does not resolve, so no
authenticated capture exists to fill this table.