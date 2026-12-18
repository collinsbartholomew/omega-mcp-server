# kiro — vendored evidence pages

Kiro (AWS) is account-gated and closed-source: there is no repository to cite and no config
schema to fixture. What `rust/docs/software/kiro/` rests on is Kiro's first-party docs at
kiro.dev — and helpfully, **every kiro.dev page publishes a Markdown twin at `<page>.md`**
with a machine-readable index at `https://kiro.dev/llms.txt`. The 2026-12-14 audit read those
twins but kept its copies at `~/research/kiro-settings.md` on one operator's machine; the
copies are gone from that disk, so the same Markdown twins were re-vendored here on
2026-12-17.

A fixture here is not a dependency: it is the page the corpus cites, frozen at a recorded
sha256, so a documentation change upstream becomes visible here instead of silently stranding
the corpus.

| | |
|---|---|
| Upstream | kiro.dev (published Markdown twin per page: `<page>.md`; index: `https://kiro.dev/llms.txt`) |
| License | © Amazon Web Services — proprietary documentation; vendored as the evidence for the corpus's own verification rows |
| Source on this disk | *(none — the original `~/research/kiro-settings.md` snapshot is not on this machine)* |
| Reference | live pages as fetched 2026-12-17 (each file records its sha256 inline) |
| Vendored on | 2026-12-17 |

## Provenance of each fixture

Each file is the **complete** published Markdown for that page, unedited except for the
provenance comment prepended to it; nothing was dropped, so the citation is the whole page.
The mapping from file to URL is mechanical — dots in the file name are the slashes of the
path: `mcp.configuration.md` is `https://kiro.dev/docs/mcp/configuration.md`. sha256 values
are recorded in each file's header; the vendored set (2026-12-17):

| fixture | sha256 (first 16) | fixture | sha256 (first 16) |
|---|---|---|---|
| `billing.md` | `449f3147d8a915ae` | `mcp.md` | `cce173641389559c` |
| `billing.add-on-credits.md` | `f3110357ef999648` | `mcp.configuration.md` | `9251622622645485` |
| `checkpoints.md` | `338520280dc40796` | `mcp.registry.md` | `fc499421b86d9ac3` |
| `cli.acp.md` | `14afd82c4ebe09da` | `models.md` | `b852eb8929028083` |
| `cli.chat.background-jobs.md` | `6710c45a2df56fb0` | `models.effort.md` | `7e0cf8a11cdbffda` |
| `cli.chat.queue-steering.md` | `775c8e15faed5dec` | `permissions.md` | `51cb09d161ddfc99` |
| `cli.headless.md` | `07455affba2a3fbc` | `privacy-and-security.firewalls.md` | `e740ab82dff262fd` |
| `cloud-sessions.md` | `fbf7037b0a64e81d` | `reference.cli-commands.md` | `5c933508bb3ea664` |
| `compaction.md` | `bfb03ba6e3333f6c` | `reference.exit-codes.md` | `cadf930223cfeca0` |
| `configuration.md` | `3f45e93402431c4a` | `reference.settings.md` | `2095e135d0f0fe01` |
| `crew.api.md` | `4647b29adcd320d2` | `reference.slash-commands.md` | `d8e9f8c5176014d3` |
| `custom-agents.md` | `f6e425e29a92874c` | `sandbox.md` | `eacaacd3a54dccc5` |
| `custom-agents.subagents.md` | `f5ac961fdefc36db` | `web.cloud-configuration.md` | `b651ef453f71729d` |
| `enterprise.enterprise-management.kgl.md` | `0c17b4ef038247c2` | `enterprise.governance.md` | `c0e844b8033884d0` |
| `enterprise.governance.api-keys.md` | `53c78bb58c103e3a` | `enterprise.tls-inspection.md` | `2edbf9012ccc14dd` |
| `hooks.md` | `da62cf43cf4810eb` | `ide.chat.autopilot.md` | `03dd78f92af6f508` |
| `ide.remote-development.md` | `c44c3e075428c2ab` | `ide.whats-new-v1.compaction.md` | `a57dbc6c76a45316` |
| `kiroignore.md` | `42ae5f70e27a2dd4` | `llms.txt` (the docs index) | sha256 in its header |

The docs landing page (`kiro.dev/docs/`) has **no `.md` twin** — it renders only as HTML —
so the machine-readable entry point for the set is the vendored `llms.txt`.

## What was removed from the corpus while vendoring (cross-client contamination)

Kiro's 2026-12-14 docs carried rows copied from **Droid's** documentation, a different
vendor's client. Verified gone-from-Kiro while checking the doc rows against these pages:

- `in_process_command` (with `details.tool`/`details.scriptPath`) — Droid's failure code;
  the string appears on **no** kiro.dev page.
- A `mcp auth` CLI command with `exits with code 1 when any server fails to authenticate` —
  Kiro documents `/mcp auth` as an **in-session slash command** (see `mcp.configuration.md`
  §Managing credentials (CLI), `reference.slash-commands.md` §`/mcp auth`); no such CLI
  command or exit-code contract exists in Kiro's docs.
- A `droid rules check` analogy, citing `kiro.dev/docs/autonomy-and-safety/permission-rules`
  — **that URL is Droid's docs path and 404s on kiro.dev**; Kiro has no rule checker.
- The MCP status vocabulary `connecting` / `needs authentication` / `failed` as "verbatim"
  `/mcp` wording — that sentence is Droid's; Kiro's documented row states are the
  organization-sign-in strings in `mcp.configuration.md` (§Set up the organization sign-in)
  plus `disabled: true` (§Disabling servers and tools).
- `agent_mode` values `auto, spec, agi, mission, autonomy` — not in any kiro.dev page; Kiro's
  documented session modes are `--mode default|spec` (`vibe` an alias of `default`), see
  `cli.headless.md` §Session mode.

The rows that carried those claims are corrected in `rust/docs/software/kiro/` to Kiro's own
documented behaviour, or moved to Not established with the contamination named.

## Anchor drift seen while vendoring

The 2026-12-14 corpus cited URL fragments such as `#requested-agent-or-mode-unavailable` and
`#hook-exit-codes`; the Markdown twins carry no explicit anchor ids (they are generated at
render time), so the doc rows now cite **section headings** of these vendored files — the
pages' own text, stable across regeneration.

## Where the port stands

Kiro's harness config (`~/.kiro/settings/cli.json` and friends) is a real surface, but these
fixtures are the *documentation* evidence behind the rows: Kiro publishes no JSON Schema for
its settings, so there is nothing schema-shaped to vendor and nothing for a config test to
parse. The claim columns in `rust/docs/software/kiro/` are tested against these pages.