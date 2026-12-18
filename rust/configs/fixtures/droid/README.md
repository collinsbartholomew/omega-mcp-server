# droid — vendored evidence pages

Droid (Factory AI) is account-gated and closed-source: there is no repository to cite and no
config schema to fixture. What `rust/docs/software/droid/` rests on is Factory's first-party
documentation, which is unusually specific — the page copies the 2026-12-14 audit relied on
lived at `~/research/*.html|txt` on one operator's machine. The pages themselves are public
and Factory publishes a raw Markdown twin for every page, so the evidence was re-vendored on
2026-12-17 from the live pages in that machine-readable form.

A fixture here is not a dependency: it is the page the corpus cites, frozen at a recorded
sha256, so a documentation change upstream becomes visible here instead of silently stranding
the corpus.

| | |
|---|---|
| Upstream | docs.factory.ai (canonical: docs.factory.com after the 2026-12-17 redirect) |
| License | © Factory AI — proprietary documentation; vendored as the evidence for the corpus's own verification rows |
| Source on this disk | *(none — the original `~/research/*.html\|txt` snapshots are not on this machine)* |
| Reference | live pages as fetched 2026-12-17 (each file records its sha256 inline) |
| Vendored on | 2026-12-17 |

## Domain drift, recorded

`https://docs.factory.ai/docs/<path>` answers **HTTP 308 → `https://docs.factory.com/<path>`**
as of 2026-12-17. Both hostnames resolve, so the corpus's existing docs.factory.ai citations
still work, but the canonical host is now factory.com and every vendored file names both. The
raw Markdown is published at `<page>.md` on the same host.

## Provenance of each fixture

| fixture | upstream page | sha256 of the raw Markdown |
|---|---|---|
| `droid-cli.settings.md` | /docs/droid-cli/settings | `27994d4392e614791216888efc17ae10900ddf828915d19f7bfdffb4f6bbffa3` |
| `droid-cli.cli-reference.md` | /docs/droid-cli/cli-reference | `f8a44056a1aadddd47b12a041a40ab4abd659bc49bda11a62927a31add35bcfd` |
| `model-independence.byok.md` | /docs/model-independence/byok | `3c4f16689275b13ea61895e07e2e0a83db8eb50b2a3f5371bb238185e360b48e` |
| `model-independence.factory-router.md` | /docs/model-independence/factory-router | `cba353058854aee5549107ffdb1d49e816772669535592c80e40a7be0ee27cce` |
| `model-independence.anthropic-linked-billing.md` | /docs/model-independence/anthropic-linked-billing | `1321b44aba00110160ba2f5a5a7f0143ac4398554221a3fa4a300c4e5d4e40f5` |
| `model-independence.index.md` | /docs/model-independence (the index page; the audit's slug `overview` is gone — see below) | `c79a405cf972decce251d7d5e8e8cf723a9379b2cef74770cabd6a9ef8c96328` |
| `harness.mcp.md` | /docs/harness/mcp | `2ced444a6be06284aef8271ee1968b6a303a28c2996ec0d01688af013a91170a` |
| `harness.hooks.md` | /docs/harness/hooks | `be0f310a5a59f75a5576468cea0e848eb03db07305d939e8c2c434c45483e6f8` |
| `harness.skills.md` | /docs/harness/skills | `e98efebdca1fd9a5fc5bf8007a91d7b87e65dd61e495c490a5454fea96f77f74` |
| `harness.plugins.md` | /docs/harness/plugins | `3cd19cc009a5821a1bd2b44d8f6ccefdc1a5aa8d995d370c53b1a4d64be6c6c0` |
| `harness.subagents.md` | /docs/harness/subagents | `d002f83fd78d2b63c8450950d6c39fdc410fdb62309ff1b8e5806958b65dfb96` |
| `harness.agents-md.md` | /docs/harness/agents-md | `0ecd9e61c19e982a98d057ae0cfeef6dcaa840bd385eb695175861375e9d1f46` |
| `harness.custom-slash-commands.md` | /docs/harness/custom-slash-commands | `62cd3f57a6a38b44d240e24cdfd1c5ecfad88d403853b0f52f6987a003de85d8` |
| `autonomy-and-safety.auto-run.md` | /docs/autonomy-and-safety/auto-run | `c2a3f9785d7becc20b228766704490bea75e9485ac4c3d1e5943a3622ca6f866` |
| `autonomy-and-safety.permission-rules.md` | /docs/autonomy-and-safety/permission-rules | `8afe0c93477f94c3ebb583041be5726d68498df26e812c525728afc8bfc9fab0` |
| `autonomy-and-safety.sandbox.md` | /docs/autonomy-and-safety/sandbox | `3f62d6e274fb27ff148917934ca9f96af0133325ec20f9609a12f45f53c34b04` |
| `enterprise.hierarchical-settings-and-org-control.md` | /docs/enterprise/hierarchical-settings-and-org-control | `3cdb82afdf9ce97036e4d947e75b7993a632d70b5c8f641f6dee0ddf77978526` |
| `api-reference.sessions.excerpt.md` | /docs/api-reference/sessions (excerpt; full-page sha256 recorded in the file header) | 643,476-byte page — see header |

Each page fixture is the **complete** published Markdown for that page, unedited except for the
provenance comment prepended to it; nothing was dropped, so the citation is the whole page.
The API reference is the one exception: it is a 643 KB per-operation document and only the
items the corpus cites were vendored, as verbatim grep windows plus the response blocks for
the cited statuses.

## Anchor drift seen while vendoring

The 2026-12-14 corpus cited URL fragments (`#file-locations-and-hierarchy`,
`#choosing-a-provider`, `#after-setup`, `#parallel-sessions-on-one-repo`,
`#manage-servers-interactively-mcp`, and `#org-level-note`) that no longer resolve on the
pages as fetched; `/docs/model-independence/overview` itself is gone (the section is now the
index page, vendored as `model-independence.index.md`). The doc rows therefore cite the
**section headings** of these vendored pages, which are the pages' own text and survive
regeneration; anchors that do still resolve (e.g. `#exit-codes`, `#merge-semantics`) are kept
where the row used them.

## Where the port stands

Droid's provider config file (`~/.factory/settings.json` with `customModels[]`) is a real
surface the port writes, but these fixtures are the *documentation* evidence behind the rows,
not a schema fixture: Factory publishes no JSON Schema for the settings file, so there is
nothing schema-shaped to vendor and nothing for a config test to parse. The writer is tested
elsewhere; the claim columns in `rust/docs/software/droid/` are tested against these pages.