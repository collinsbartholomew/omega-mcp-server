# The 20-client adapter build — tracker and contract

Every client in `rust/docs/software/<slug>/` that has documentation but **no
recovery adapter**. As of 2026-12-17: 42 clients are documented, 22 have an
adapter in `rust/crates/omega-autosvc/src/recovery/adapters.rs`, and the 20
listed here do not.

Rule 51 is the reason this file exists:

> *"A status that is documented but not reachable from that surface is an
> unfinished requirement."*

The research is finished. The surface is not. A documented client that the tool
cannot detect, report and repair is a documented client the operator cannot
actually use when it breaks.

## The two vocabularies, and why they must not be mixed

The operator's standing distinction, recorded here because every agent below
needs it and getting it backwards produces the wrong mechanism:

| | **Provider** | **Software** |
| --- | --- | --- |
| What it describes | The upstream API's answer | The client's own runtime |
| Vocabulary | **Status codes** | **Runtime blocks, crashes, errors** |
| Where it lives | `rust/docs/providers/<FAMILY>/status-codes.md` | `rust/docs/software/<slug>/` |
| Hard block means | Subscription, plan, spend limit, revoked key — the account cannot serve the model until the operator changes something outside the tool | A corrupted config, a destroyed evidence file, a GUI-only marketplace install, a lock held by another process |
| The right verb | Tell the operator exactly what to change and where; never bench an account for a condition a wait would clear; never crash or interrupt the calling agent's session | Detect, snapshot, and repair in place where the client's own documented behaviour preserves evidence; report with the exact action otherwise |

**A provider status is never a software crash and a software crash is never a
provider status.** A `429` is the provider's rate limit. A client that will not
start because its config will not parse is a software failure. Conflating them
makes the tool bench an account for the client's bug, or report a client crash
as though the operator needed to buy a subscription.

## The provider hard block, named

Some provider statuses look like transient limits and are not. The corpus
already documents the sharpest case, in
`rust/docs/providers/ANTHROPIC/status-codes.md`:

> the spend-cap `429` (no `retry-after`, `error_code`
> `enforced_spend_limit_reached`, fails until access resumes)

That is a **hard block wearing a rate-limit's clothes**. Treating it as a limit
benches the account for 15 seconds, rotates to the next account, hits the same
wall, and the operator's agent is interrupted by a rotation loop that can never
succeed. Treating it as a rejection tells the truth: the spend limit must be
raised, and until it is, no account and no wait helps.

The same shape appears wherever a provider gates a model on a plan. The record
holds a real instance from Antigravity's model-availability table:

> *"\*\* Available on Google AI Pro for non-trial subscriptions only."*

**Investigating the statuses is what tells you which is which.** That is not
optional reading before writing a verb — it is the input that decides whether
the verb waits, rotates, or tells the operator to go and change something.

## What "done" means for one client

1. **An adapter exists** in `adapters.rs` with the client's `slug`, its
   declared `Shape`, its artifact roots, and its credential keys.
2. **Every failure class the client documents is either covered or named.** The
   14 classes are in `recovery/registry.rs`; the 13 not yet implemented are
   specified in `verify/research/RECOVERY-REMAINING-CLASSES.md`.
3. **The hard blocks are named explicitly**, each with the exact action and the
   destination the operator must go to. A class the tool cannot fix on its own
   says so — rule 51 requires the surface to name the route out, not report a
   failure with none.
4. **Nothing crashes and nothing interrupts the calling session.** A repair that
   would take the operator's agent offline is a defect, not a behaviour.
5. **The evidence invariant holds** (rule 52): snapshot before acting, re-read
   and re-validate after. Clients that destroy their own evidence on write are
   detected, not followed.
6. **A test exists** that would fail if the adapter were removed, and the test
   runs on the build box.

## The build box

Nothing compiles on the workstation any more — the operator's instruction of
2026-12-17. Every check and test goes here:

```
cd /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER
OMEGA_BUILD_HOST=ibssh_kbvybnktrz2rrdrxvdzbza3jte@ssh.instabox.sh \
  ./rust/remote-test.sh test omega-autosvc --lib
```

Edit locally, test remotely. The box is a disposable build target: `rsync
--delete` erases anything written there, so no source edit ever happens on it.
Free its storage with `./rust/remote-test.sh reclaim` when the printed target
size grows; that removes `target/` only, never the source or `Cargo.lock`.

## The roster

15 implementations, 20 clients. Each agent owns its client outright and edits
`adapters.rs` only in its own client's region — the file is shared, so an agent
that reformats another's block orphans work that was already landed.

| # | Client | Doc lines | Owner | Status |
| --- | --- | --- | --- | --- |
| 1 | `amp` | 389 | `simon-ad-amp` | **landed** 1,717 lines, registered |
| 2 | `junie` | 385 | `andre-ad-junie` | **landed**, registered; two defects under review |
| 3 | `trae` | 376 | `jan-ad-trae` | **landed** 2,046 lines, registered |
| 4 | `roo-code` | 376 | `felipe-ad-roocode` | **landed**, registered |
| 5 | `kiro` | 364 | `candice-ad-kiro` | **landed** ~1,640 lines, registered |
| 6 | `aider` | 349 | `karen-ad-aider` | **landed** 634 lines, registered |
| 7 | `msty` | 301 | `constance-ad-msty` | **landed** 1,407 lines, registered |
| 8 | `windsurf` | 294 | `massimo-ad-windsurf` | **landed** 787 lines, registered |
| 9 | `chatgpt-desktop` | 292 | `valentina-ad-chatgptdesktop` | **landed** 1,706 lines, registered |
| 10 | `jetbrains-ai` | 290 | `bianca-ad-jetbrainsai` | **landed** 476 lines, registered |
| 11 | `llm-vscode` | 266 | `luka-ad-llmvscode` | **landed** 879 lines, registered |
| 12 | `codeium` | 257 | `akiko-ad-codeium` | **landed** 1,346 lines, registered |
| 13 | `void` | 257 | `pepper-ad-void` | **landed** 151 lines, registered |
| 14 | `copilot-chat` | 196 | `alejandra-ad-copilotchat` | **landed** 843 lines, registered |
| 15 | `sourcegraph-cody` | 155 | `sarah-ad-cody` | **landed** 2,550 lines, registered |
| 16 | `librechat` | 163 | `tiago-ad-librechat` | **landed** 166 lines, registered |
| 17 | `warp` | 179 | `cindy-ad-warp` | **landed** 343 lines, registered |
| 18 | `wave` | 186 | `cleo-ad-wave` | **landed** 166 lines, registered |
| 19 | `avantenvim` | 191 | `carlos-ad-avantenvim` | **not landed** — provider unavailable |
| 20 | `codecompanionnvim` | 152 | `athena-ad-codecompanionnvim` | **not landed** — provider unavailable |

**18 of 20 landed on 2026-12-17.** Every one is declared `pub mod` in `recovery/adapters.rs`; the crate compiles.

## The two that did not land, and why

`avantenvim` and `codecompanionnvim` are both Neovim plugins configured in **Lua**, and there is no `Shape` variant for a Lua module. Neither agent wrote a file before the model provider stopped answering.

`carlos-ad-avantenvim` had done the research before it died: it fetched Neovim's own `lua.txt` and `starting.txt` to establish `stdpath("state")` per platform, then grepped `adapters.rs` for the shape and registration surface. That work survives in the session and the next agent should redo only what was not written down.

## What the provider did, in the order it failed

Four distinct failures, and only the first was fixable by changing the work:

| Failure | What it was | Response |
| --- | --- | --- |
| `LLM stream received no data for 2m0s` | The stream stalled mid-generation. Fourteen agents lost this way, always having composed a ~650-line file and emitted it in one message. | **Write in pieces.** Small `edit` calls, re-read before each. This is why 18 of 20 landed even as the provider failed. |
| My own scoping error | I asked for a 674-line adapter when the codebase's norm is **35-69 lines** (`chatbox` 35, `codex_cli` 35, `gemini_cli` 35, `claude_code` 69). Eight agents lost to it. | **Right-size the task.** Exhaustiveness goes in the report, not the file. |
| `no eligible account for <model>` | Every nvidia account ineligible, for every nvidia model. | Move model, then provider. |
| `queue max_wait_ms limit reached` / "The service is busy" | The provider overloaded, then selling priority retries. | **Nothing to do.** This is an external limit. |

Bedrock's credentials had expired and `gemini-3-8-flash` does not exist on the endpoint, so by the end there was no working model at all.

## The defect pattern the adapters found, which outlives all of them

Eighteen adapters wrote against a registry whose data layer declares more than its decision layer implements. Nine gaps, found independently:

- **`home_path` never inserted a separator** — every one of its 57 call sites produced `<home>.claude/settings.json`. All 22 pre-existing adapters pointed at directories their clients do not use, and the registry's own test asserted the joined form and was failing. *Found by `andre`; fixed.*
- **`Shape::Yaml` did not exist**, while `continue_` declared `.continue/config.yaml` as `Shape::Json` to hide it. *Found by `karen`; variant added.*
- **`detect_config_corrupt` matches only `Shape::Json`**, so a `Jsonc` or `Toml` adapter gets no corruption detection. *Found by `alejandra` and `luka`.*
- **`detect_credential_invalid`'s recorded-401 arm was unreachable** — first behind an `fs::read(...).ok()?`, then behind the shape gate. *Found by `luka` and `sarah`; fixed twice, because the first fix was half-applied.*
- **Six of twenty `Artifact` fields are write-only** — `irreversible`, `db_error_code`, `retention_setting`, `default_roots`, `lock_name`, `resets_to_empty` are declared by adapters and read by no detector.
- **`shape_is_parseable` claims four shapes "can be parsed, validated and round-tripped"** while `detect_config_corrupt` handles one.
- **`detect_provider_endpoint_dead`'s recorded-404 arm has no shape gate**, so one recorded response is reported once per artifact.
- **`runner::repair` falls back to Chatbox's `"config-backup-"` pattern** when an adapter declares no backups, and its generic tail advises deleting the file — which for `amp` would destroy `amp.mcpServers`.
- **`writers/amp.rs` writes `{"amp": {"mcpServers": …}}`** while Amp's schema is `patternProperties: {"^amp\\.": true}` with `additionalProperties: false`. **A bare `amp` key does not match**, so the tool writes a config the client rejects. *Found by `simon`.*

That is one problem, not nine: **the data layer declares things the detection layer does not implement.** Every agent worked around it locally, which is how it stayed invisible — and `valentina` named the mechanism exactly: *"a second local join is how the 57 call sites that produced `<home>.claude/settings.json` stayed invisible for as long as they did."*

## Two corpus defects five agents found independently

**The README identity tables say `UNVERIFIED` while their sibling files document the facts.** Found by `andre`, `bianca`, `luka`, `constance` and `simon`. `constance` put it best: *"The identity table asks a question the research already answered; read alone it is a dead end."* For `msty` the true answer is stronger than the marker — no file names a provider at all.

**Seven clients cite research evidence that is not in the repository.** 34 citations point at `~/research/` on one operator's home directory: `amazon-q`, `amp`, `droid`, `jetbrains-ai`, `junie`, `kiro`, `tabnine`. Zero providers affected. Rule 26's prohibition applied to the research rather than the tests.

Rows 1-15 are the first dispatch, launched 2026-12-17. Rows 16-20 are the second
wave, dispatched as the first reports, so no agent waits on a slot and none is
idle while work exists.

Each of the first fifteen owns **one file**:
`rust/crates/omega-autosvc/src/recovery/adapters/<snake_case slug>.rs`. No two
agents write the same file, which is why this is a directory and not the shared
`adapters.rs` — fifteen agents appending sixty lines each to one file is how work
gets orphaned, and rule 31 exists because it happened before.

## The verification the operator asked for separately

The 100+ provider implementations are verified by the special agents
(`qwen/qwen4-35b-a3b`), not by the 15 above. Their remit is the provider half
of the table above: every family's `status-codes.md` checked against what the
code actually does with that status, the hard blocks named, and the info fed
back to the caller improved so a blocked agent is told the truth instead of
being interrupted.

That split is deliberate. Verifying a provider's implementation needs someone
whose word closes a claim; writing an adapter needs someone who can move fast
across 20 clients. Mixing them makes both slower.