# chatbox — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/ChatboxAI/chatbox |
| License | GPL-3.0 |
| Source on this disk | /home/omega/@OMEGA/@PROJECTS/repos-src/chatbox |
| Reference | 1120dbe63fce3928f7ec0dd59430cd4269f1b2b9 |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.config.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.settings-schema.ts` | packages/chatbox-core/src/domain/settings/settings-schema.ts — `ProviderSettingsSchema`, `SettingsSchema` |
| `valid.config.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- settings-schema.ts sha256 7ebf133b8a467d3b…

## What the excerpt omits

Providers are a record keyed by provider id; each entry carries `apiKey`, `apiHost`, `apiPath` and its `models` with their metadata. The file itself is `config.json` in the Electron userData directory (`~/.config/xyz.chatboxapp.ce` on Linux).

## Where the port stands

The port has **no writer for this client**. The test module that reads these fixtures asserts what the config must contain and names the writer as the missing piece, so the gap is a fact in the suite rather than a silence.

## Linux path

`~/.config/xyz.chatboxapp.ce/config.json (Electron userData)`

The same cell appears in `rust/configs/software.40.md` for **Chatbox**, and the test asserts the two agree.
