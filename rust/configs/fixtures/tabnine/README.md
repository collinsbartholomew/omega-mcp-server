# tabnine — vendored evidence pages

Tabnine is account-gated and its clients are closed-source, so there is no repository to cite
and no config schema to fixture. What `rust/docs/software/tabnine/` rests on is Tabnine's
published documentation at **docs.tabnine.com** (a GitBook site), which happens to publish two
machine-readable surfaces the corpus used and can keep using:

1. **A Markdown twin of every page** — append `.md` to any page URL.
2. **A documentation query endpoint** — `GET <any-page>.md?ask=<question>&goal=<user_goal>`
   returns a direct answer plus sources. (It is Cloudflare-gated: plain `curl` is sometimes
   answered with a challenge, so a browser User-Agent is needed to reproduce the captures
   below.)

The 2026-12-14 audit read both surfaces and kept its copies at `~/research/tn*.md`,
`~/research/tnp-*.md` and `~/research/ask?.txt` on one operator's machine; those copies are
gone from that disk, so the same Markdown twins and the same questions were re-vendored here
on 2026-12-17.

A fixture here is not a dependency: it is the page or answer the corpus cites, frozen at a
recorded sha256, so a documentation change upstream becomes visible here instead of silently
stranding the corpus.

| | |
|---|---|
| Upstream | docs.tabnine.com (Markdown twin per page; `?ask=`/`?goal=` query endpoint; index at `/main/sitemap.md`) |
| License | © Tabnine — proprietary documentation; vendored as the evidence for the corpus's own verification rows |
| Source on this disk | *(none — the original `~/research/tn*.md`, `tnp-*.md`, `ask?.txt` snapshots are not on this machine)* |
| Reference | live pages and live query responses as fetched 2026-12-17 (each file records its sha256 inline) |
| Vendored on | 2026-12-17 |

## Provenance of each fixture

| fixture | upstream page | sha256 (first 16) |
|---|---|---|
| `getting-started.tabnine-cli.md` | /main/getting-started/tabnine-cli | `83ced1a3029a2bc9` |
| `getting-started.tabnine-cli.features.settings.md` | /main/getting-started/tabnine-cli/features/settings | `da1e833abf59c0ce` |
| `getting-started.tabnine-cli.features.settings.settings-reference.md` | /main/getting-started/tabnine-cli/features/settings/settings-reference | `a12ae79891c62b2b` |
| `getting-started.tabnine-cli.features.commands.md` | /main/getting-started/tabnine-cli/features/commands | `3b1de6755104315a` |
| `getting-started.tabnine-cli.features.hooks.md` | /main/getting-started/tabnine-cli/features/hooks | `ba223495f9f1797f` |
| `getting-started.tabnine-cli.troubleshooting.common-issues.md` | /main/getting-started/tabnine-cli/troubleshooting/common-issues | `3c17229acf69c773` |
| `getting-started.tabnine-agent.mcp-intro-and-setup.mcp-server-config.md` | /main/getting-started/tabnine-agent/mcp-intro-and-setup/mcp-server-config | `a31f8ecfe5f951bd` |
| `getting-started.tabnine-plugin-for-opencode.sign-in-and-models.md` | /main/getting-started/tabnine-plugin-for-opencode/sign-in-and-models | `97d7b4b174387944` |
| `getting-started.tabnine-plugin-for-opencode.scripts-and-ci.md` | /main/getting-started/tabnine-plugin-for-opencode/scripts-and-ci | `38cc8a281940cfbb` |
| `getting-started.tabnine-plugin-for-opencode.troubleshooting.md` | /main/getting-started/tabnine-plugin-for-opencode/troubleshooting | `1b840b7802e70aaa` |
| `administering-tabnine.self-managed-models.md` | /main/administering-tabnine/managing-your-team/settings/models-settings/self-managed-models | `c3f5fedc8074821f` |
| `administering-tabnine.llm-priority-scheduling.md` | /main/administering-tabnine/managing-your-team/team-management/llm-priority-scheduling | `77f414f797803741` |
| `sitemap.md` | /main/sitemap.md (the site index) | sha256 in header |

Each page fixture is the **complete** published Markdown twin, unedited except for the
provenance comment prepended to it. The seven `ask*.md` files are re-runs of the corpus's
doc-endpoint questions; each records the exact question, the goal, the endpoint URL form and
the response sha256.

## What the excerpts omit

Nothing on the page side — the whole Markdown twin is vendored. On the query side the
omission is inherent: the endpoint's answer is **model-generated and non-deterministic**. The
2026-12-17 re-runs agreed in substance with every claim the corpus drew from the 2026-12-14
captures (exit codes not specified; the base-URL format not specified; the 1B/5B/50B token
limits; the three-layer config precedence; the `[tabnine] No Tabnine models available`
startup notice; no generic rate-limit message; the `Login required` placeholder), and the
re-runs are more detailed in places — the limits answer adds that release notes removed the
1-billion-token monthly cap for **on-prem deployments**, and the model-picker answer names the
`tabnine/login-required` and `tabnine/models-unavailable` placeholders. Those additions are
recorded in the doc rows.

## Path drift seen while vendoring

The 2026-12-14 corpus cited `…/settings/settings-reference.md`; the page now lives at
`…/features/settings/settings-reference.md` (the old path returns GitBook's "Page Not Found"
page, which is itself useful evidence of the move). The rows cite the vendored file under its
current path.

## Where the port stands

Tabnine's surfaces are real config files (`~/.tabnine/opencode/config/opencode.json`,
`~/.tabnine/agent/settings.json`, `.tabnine/mcp_servers.json`), but these fixtures are the
*documentation* evidence behind the rows: Tabnine publishes no JSON Schema for its settings,
so there is nothing schema-shaped to vendor and nothing for a config test to parse. The claim
columns in `rust/docs/software/tabnine/` are tested against these pages.