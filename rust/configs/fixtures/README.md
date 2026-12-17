# Vendored client-config fixtures

The configuration-structure sources named in `rust/configs/software.40-sources.md`, vendored into
this project and turned into tests. A fixture is **not a dependency**: the port reads it and must
reproduce the client's own behaviour. The point of vendoring is that a client's schema change
upstream becomes a failing test here rather than a silent divergence in the field.

Each client directory holds:

| file | what it is |
|---|---|
| `README.md` | which upstream file and which reference each fixture came from, what the excerpt omits, and where the port stands |
| `schema.*` | an excerpt of the schema/struct file that defines the client's config structure |
| `valid.*` | a minimal valid example config for that client |
| `invalid.*` | a minimal invalid one — the shape the client (or the port) refuses |

Every `README.md` records the upstream repository, the license, the path the source was read from on
this disk, the reference (a commit where one was recorded), the sha256 of the upstream file, and
which properties of a large schema were kept. Where a client has no public repository reachable on
this disk (`hermes`, `deepai`) or no ref was recorded (`jan`, `wave`, `librechat`), the README says
so rather than implying a pin that does not exist.

## Rules these fixtures follow

- **Traceable.** A fixture names an upstream file and a reference. Excerpts are excerpts: each README
  lists exactly what was kept and what was dropped, so an auditor can rebuild the excerpt from the
  source at the reference.
- **Small.** A schema excerpt, not a repo: one property set or one struct, plus two tiny examples.
  The one large fixture is Continue's `ModelDescription`, because its provider enum *is* the
  validation surface that refuses an unknown provider.
- **Hermetic tests.** The tests that read these fixtures use temp dirs, no network and no operator
  `HOME`. The one writer that reaches for `HOME` (goose's shell-rc credential export) runs under an
  environment guard that restores it.
- **No silent skips.** A client with no writer gets a test that reads its fixtures, asserts what the
  config must contain, and names the writer as the missing piece.

## Covered here (19 clients)

| directory | upstream repository | reference | inventory row | port writer |
|---|---|---|---|---|
| `crush` | charmbracelet/crush | `.oss-src/crush` @ `46995314` | Crush | `crush rc` |
| `claude` | anthropics/claude-code | `repos-src/claude-code` @ `2c55fe5e` | Claude Code | `claude config` |
| `codex` | openai/codex | `.oss-src/codex` @ `9596d6e4` | Codex CLI | `codex config` |
| `hermes` | *(no public source on this disk)* | documented shape | — | `hermes config` |
| `antigravity` | google-gemini/gemini-cli (Antigravity is a fork) | pinned in `omega/tests/clientconf/.pin` @ `6eca3d0`; clone @ `1ae374fd` | Gemini CLI | `antigravity config` |
| `goose` | aaif-goose/goose | pinned in `omega/tests/clientconf/.pin` @ `6eca3d0` | — | `goose config` |
| `deepai` | *(no public source)* | documented shape | — | `deepai-code config` |
| `zed` | zed-industries/zed | `research/zed.git` @ `3c13985` | Zed | `zed settings` |
| `continue` | continuedev/continue | `repos-src/continue` @ `5522c6f4` | Continue | — |
| `cline` | cline/cline | `repos-src/cline` @ `df56020e` | Cline | — |
| `roo-code` | RooCodeInc/Roo-Code | `repos-src/roo-code` @ `b867ec91` | Roo Code | — |
| `kilo-code` | Kilo-Org/kilocode | `repos-src/kilo-code` @ `a360e0ee` | Kilo Code | — |
| `jan` | janhq/jan | research excerpt, ref unrecorded | Jan | — |
| `wave` | wavetermdev/waveterm | research excerpt, ref unrecorded | Wave | — |
| `librechat` | LibreChat-AI/LibreChat | research excerpt, ref unrecorded | LibreChat | — |
| `chatbox` | ChatboxAI/chatbox | `repos-src/chatbox` @ `1120dbe6` | Chatbox | — |
| `cherry-studio` | kangfenmao/cherry-studio | `repos-src/cherry-studio` @ `db9f17a7` | Cherry Studio | — |
| `avante` | avante-corp/avante.nvim | `research-scratch/avante` @ `ca06d157` | avante.nvim | — |
| `codecompanion` | olimorris/codecompanion.nvim | `research-scratch/cc` @ `bebdb352` | codecompanion.nvim | — |

The inventory rows marked "—" are the clients with no row in `software.40.md`; their paths are
asserted against the fixture and the port's own resolver instead. Nothing in the account-gated group
of `software.40-sources.md` (Cursor, Windsurf, Amp, Droid, Kiro, Copilot, Tabnine, Codeium, Msty,
ChatGPT Desktop, JetBrains AI, Junie, Amazon Q, Trae) is vendored: those clients cannot take a
provider config file at all, so they stay documented uniqueness cases rather than fixtures.

## The tests that read them

`rust/crates/omega-agent-studio/tests/client_config_fixtures.rs` — one module per client, plus a
cross-checks module that keeps the set honest:

* a valid config still parses after the port's writer has owned the file,
* an invalid config is refused (or falls back the way the client itself does),
* the Linux path the port resolves is the one `software.40.md` records,
* the writer's output is idempotent and merge-only (the operator's own lines survive),
* and for the clients with no writer, the fixture's requirements are asserted and the writer is
  named as the missing piece.

```sh
TMPDIR=$PWD/target/tmpx cargo test -p omega-agent-studio --offline --test client_config_fixtures
```