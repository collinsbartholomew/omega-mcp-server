# jetbrains-ai — vendored evidence excerpts

JetBrains AI Assistant is account-gated and publishes no config schema, so there is nothing
here to turn into a config test. What this directory holds instead is the **evidence** behind
`rust/docs/software/jetbrains-ai/`: the rows in that folder used to cite page snapshots kept at
`~/research/jb-*.html|txt` on one operator's machine (the 2026-12-14 finding). The snapshots
are gone from that disk, but the pages themselves are public, so the excerpts were re-vendored
from the live pages on 2026-12-17 and every doc row now cites a path in this directory.

A fixture here is not a dependency: it is the passage the corpus relies on, quoted verbatim,
so a schema or wording change upstream becomes visible here instead of silently stranding the
corpus.

| | |
|---|---|
| Upstream | www.jetbrains.com/help/ai-assistant/ (JetBrains AI Assistant 2026.3 help) |
| License | © JetBrains s.r.o. — proprietary help pages; quoted here as evidence for the corpus's own verification rows, not redistributed as product |
| Source on this disk | *(none — the original `~/research/jb-*.html\|txt` snapshots are not on this machine)* |
| Reference | live pages as fetched 2026-12-17; each file records the page's own revision date from its footer |
| Vendored on | 2026-12-17 |

## Provenance of each excerpt

| file | upstream page | page revision (footer) | sha256 of raw HTML |
|---|---|---|---|
| `use-custom-models.quotes.md` | /help/ai-assistant/use-custom-models.html | 07 December 2026 | `122804735659b4503f0de0cf094c4e90315576fc3aa3a7b57f98acae5e0a7b98` |
| `mcp.quotes.md` | /help/ai-assistant/mcp.html | 14 August 2026 | `c09c71186daad4e667716f766aa38461dae5d63b2ce2e7b88215201f380d85d8` |
| `bring-your-own-key-byok.quotes.md` | /help/ai-assistant/bring-your-own-key-byok.html | 04 August 2026 | `fb9eaf17427cc9d93759a131b00c3983e35a45fd5711c1789e142312aa0a8886` |
| `chat-mode.quotes.md` | /help/ai-assistant/chat-mode.html | 03 August 2026 | `9839af0c6c8e5ec02c2cd4cb8aff734d1cb741a81d109e22f9e637cf667c8bac` |
| `configure-project-rules.quotes.md` | /help/ai-assistant/configure-project-rules.html | 27 May 2026 | `9a3ab9888fe5dfaa583009280076b0e5b7ca5b456d78c3d20da589769bf9d162` |
| `licensing-and-subscriptions.quotes.md` | /help/ai-assistant/licensing-and-subscriptions.html | 14 October 2026 | `53c895923609150aaf6e3daf63e302fe4ad660ee1504110d8afdd702d9dc85f9` |
| `agent-skills.quotes.md` | /help/ai-assistant/agent-skills.html | 07 October 2026 | `9e7c28c4e4ba7a3e9af8b09fbaf805182a488f1f285311f62b38387e441cbe48` |

Each file's header records the same URL, fetch date and sha256 inline, plus exactly which
sections were kept and which were dropped, so the excerpt can be rebuilt from the page at the
reference above. Re-fetching a URL and diffing against the excerpt is the verification loop.

## What the excerpts omit

Whole-page text conversions minus site navigation, unrelated sections (chat UI basics, the
IDE-as-an-MCP-server surface, per-language tool catalog subsections) and footer link lists.
The individual MCP tool names the corpus cites (`xdebug_*`, `execute_run_configuration`,
`get_run_configurations`) are evidenced by verbatim grep windows around their first
occurrence on the page rather than by the multi-megabyte tool catalogue they appear in.

## Anchor drift seen while vendoring

The 2026-12-14 corpus cited URL anchors such as `#how-automatic-assignment-works`,
`#connect-a-third-party-ai-provider` and `#use-a-custom-model-for-ai-completion`. JetBrains
regenerates its help-page anchors per build: `connect-a-third-party-ai-provider` and
`use-a-custom-model-for-ai-completion` no longer resolve on the page as fetched 2026-12-17
(the sections live on under new ids — `provide-your-own-api-key`, `ai-completion-provider`).
The doc rows therefore cite **section headings in these excerpts**, which are the page's own
text and survive anchor regeneration; only anchors verified present today are still cited.

## Where the port stands

JetBrains AI has no writer in the port (no on-disk config file exists to write), and this
directory is evidence-only: no test reads it, because there is no config structure to enforce.
`rust/docs/software/jetbrains-ai/README.md` records the same state.