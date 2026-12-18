# amp — vendored evidence artefacts

Amp (ampcode.com, Sourcegraph) is account-gated and closed-source, so there is no repository
to cite and no config schema to fixture. What `rust/docs/software/amp/` rests on is Amp's own
published documentation plus two **machine-readable artefacts** Amp publishes about itself:

| fixture | upstream | what it is |
|---|---|---|
| `cli-settings.schema.json` | `https://ampcode.com/cli-settings.schema.json` | the Amp CLI settings JSON Schema (draft-07), referenced from the docs as `{"$schema": "…", "amp.showCosts": true}` |
| `openapi.json` | `https://ampcode.com/api/v2/openapi.json` | the Amp External API OpenAPI 3.0 document — the HTTP surface Amp *serves* |

The 2026-12-14 audit downloaded both and kept its copies at `~/research/amp-cli-settings.schema.json`
and `~/research/amp-openapi.json`; those copies are gone from that disk. Both URLs are public
and were re-fetched on 2026-12-17, so the artefacts are vendored here **unmodified** (their
sha256 is in each file's header and below) — they are the citation of record for the rows
that rest on them, and a schema change upstream becomes visible here instead of silently
stranding the corpus.

| | |
|---|---|
| Upstream | ampcode.com (Sourcegraph) |
| License | © Sourcegraph — proprietary documentation/artefacts, vendored as the evidence for the corpus's own verification rows |
| Source on this disk | *(none — the original `~/research/amp-*` downloads are not on this machine)* |
| Reference | live artefacts as fetched 2026-12-17 |
| Vendored on | 2026-12-17 |

## Provenance of each fixture

| fixture | upstream URL | bytes | sha256 |
|---|---|---|---|
| `cli-settings.schema.json` | https://ampcode.com/cli-settings.schema.json | 9,688 | `c480248cba0f661d0ce1fc1ff00a26073ac91cb0abb4cdc025fd61baef341fdb` |
| `openapi.json` | https://ampcode.com/api/v2/openapi.json | 452,869 | `1ae95f83a4b0e26991f0600fa09ddaced8557d4f06fd448779426fb8cf9711d5` |

Nothing was dropped or reformatted: the whole schema and the whole OpenAPI document are the
fixtures. (The OpenAPI document is large, but an excerpt would break its internal `$ref`
graph — and it is a single self-contained artefact, not a page.)

## Drift measured between the 2026-12-14 read and the 2026-12-17 re-fetch

Recorded because the doc rows carried the old numbers, and rule 24 requires the docs to
describe today:

- **OpenAPI size:** 445,843 bytes → **452,869** bytes.
- **OpenAPI paths:** 42 → **43**.
- **Operations carrying a `500` response:** 54 → **55** (the doc's "present on 54 of 42
  paths' operations" is now 55 of 43).
- **Schema properties:** the doc's "22 declared `amp.*` properties" is **21 `amp.*`
  properties** today (plus the `$schema` meta key). `patternProperties {"^amp\.": true}` and
  `additionalProperties: false` are unchanged, as is the definitions set
  (`mcpMatchCondition`, `stdioMCPServer`, `httpMCPServer`).
- Every response-description string the status table quotes (the two 429 rate-limit
  messages, `File exceeds 1 MiB`, the 422 work-limit message, the 402 credit messages, the
  202/201 shapes, the 401/403/404 variants) is present verbatim in the 2026-12-17 document;
  the `204` rows' descriptions read "Thread successfully deleted" / "The thread was
  updated" / "The thread was marked" (the doc paraphrased them as "No content").

## Where the port stands

Amp's settings surface is real (`~/.config/amp/settings.json`, `.amp/settings.json`), and
this schema is the machine-readable shape of it — but Amp documents no behaviour contract
for its parser (the docs explicitly say schema validation is editor-opt-in), so these
fixtures stay evidence-only: no test enforces them, and the rows in
`rust/docs/software/amp/` are verified against them by reading.
## File purity

The two JSON fixtures are vendored **byte-identical** to the upstream artefacts: no comment
header, no reformatting. Their sha256 values in the table above are the sha256 of the files
on disk, so `sha256sum rust/configs/fixtures/amp/*.json` reproduces them and a re-fetch of
the upstream URLs can be diffed byte-for-byte. Provenance lives here in the README rather
than in the files, because a prepended comment would invalidate the hash.
