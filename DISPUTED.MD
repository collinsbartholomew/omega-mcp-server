# DISPUTED.MD — continuous project analysis & critique ledger

## How to interact with this file (read this first)

This file is the project's "not-so-fast, hold on a moment" critique ledger. It is
append-only by dispute entry. Any agent (including the orchestrator) may:

1. **Read it** to see what is flagged as not-flawless, why, and what is
   recommended next. Entries carry a stable id (X-001, X-002, ...), a severity,
   the file/line(s) implicated, and a status.
2. **Mark a report done** by appending a resolution note under the entry id in
   this exact form:

   ```
   ## RESOLVED X-00N — <short title>
   fixed by: <agent or "human"> <date>
   how: <one sentence on what changed>
   verified by: <test/command that now passes>
   ```

   Only the author of a dispute or the orchestrator may mark it resolved.
3. **Dispute a report** by appending a counter-note under the same id, explaining
   why the flag is wrong or the recommended fix is off-path. The ledger keeps
   both sides; it never deletes.
4. **Add a new finding** as `## X-00N — <title>` (next free number) with the
   fields below. Re-read the file first (rule 31: never overwrite a newer state).

Each entry has these fields:
- **Severity:** `critical` | `major` | `minor` | `doc`
- **Status:** `open` | `in-progress` | `resolved` | `rejected`
- **Files:** paths + line numbers
- **Why it is not flawless:** the defect, and why a claim of "done" would be
  premature
- **Recommendation:** the exact next step
- **Test that must pass:** the specific test/command that gates the fix

The ledger is expandable to any point. Questions, scope, and recommendations may
be changed at any time to fit the correct path — but never by deleting an entry.

---

## X-001 — MCP `bridge mcp` single instance does not serve the launcher's stdio (LIVE FAILURE)

- **Severity:** critical
- **Status:** open
- **Files:** `rust/crates/omega-autosvc/src/bridgemcp.rs` (and the same surface in
  `rust/crates/omega-agent-studio/src/bridgemcp.rs` per rule 59 move)
- **Why it is not flawless:** `bridge mcp` binds TCP port 8092 and becomes "the
  single instance" that serves only TCP connections (`serve_mcp` →
  `serve_connection`). Later clients hit `AddrInUse` and **join** (proxy their
  stdio↔8092 via `join_instance`). The *first* client to launch into a free 8092
  becomes the single instance — but its OWN stdin/stdout is never served, so
  that client's MCP `initialize` hangs/fails. Reproduced live: bound 8092, sent
  `initialize` over stdin, got empty stdout, exited on timeout.
  AGENTS.md rule 59 (2026-12-17) codifies the correct behavior: "the daemon
  binds the MCP port and hosts the one instance for its whole life ... With no
  daemon running, the client-launched instance serves the launching client's own
  stdin/stdout beside its TCP accept loop." A documented uniqueness case against
  Go's per-client stdio server (rule 6).
- **Recommendation:** Make the single instance serve the launching client's
  stdio directly (from the `McpServer`) in addition to its TCP accept loop, so
  whichever client lands first gets answered. Or host the MCP surface from the
  daemon (rule 59 preferred) so it is long-lived and never dies with a
  launcher. Every client-launched `bridge mcp` must answer its launcher
  regardless of whether it is the binder or a joiner.
- **Test that must pass:** launch `omega-auto-services bridge mcp </dev/null`,
  send an MCP `initialize` frame on stdin, assert stdout contains a
  `serverInfo`/`capabilities` response and exit code 0; assert a second launch
  joins and also gets a response.
- **Related rule:** 59 (MCP surface daemon-hosted + client serves own stdio),
  6 (documented uniqueness case), 36 (bind is first network touch).

## X-002 — Models registered without image capabilities in client configs

- **Severity:** major
- **Status:** open
- **Files:**
  - `rust/crates/omega-agent-studio/src/service.rs` (registration fold,
    `capability_for_catalog_entry`, media-probe targeting)
  - `rust/crates/omega-agent-studio/src/clients.rs` (rc/Zed writers read
    `supports_image`)
  - `rust/crates/omega-agent-studio/src/capability.rs` (`Capability` struct)
- **Why it is not flawless:** The `--supports-images` flag a client config
  carries is written from `meta.images[id]` (`service.rs:5249`), which equals
  `state.model.image_support == "yes"` (`service.rs:2949`). `image_support`
  becomes `"yes"` only via two paths:
  (a) `catalog.vision[id] == true` — the provider's `/v1/models` answer declares
      `"vision": true` → `service.rs:3094` sets it with NO probe; most providers
      do NOT include a `"vision"` field, so this path is dead for them.
  (b) a media probe returning a `Reads` verdict for "image" →
      `service.rs:3330` (`set_media_support`).
  The `Capability` struct (`capability.rs`) has NO `image` field at all, and
  `capability_for_catalog_entry` (`service.rs:2981`) only sets `active` and
  `context_window` — it never populates image capability from probe/provider
  metadata. So for any provider that does not declare `"vision": true` in its
  catalog answer, image capability can only come from a media probe, and the
  media-probe path is currently the failing one (see X-003).
- **Recommendation:** (1) Give `Capability` an `image: Fact<bool>` field and
  populate it in `capability_for_catalog_entry` from provider metadata AND from
  the media probe verdict, so image support is established before registration.
  (2) Ensure the media probe actually runs for every new model and every model
  with no established media verdict (the targeting at `service.rs:4361-4386`
  looks correct on paper but the live configs show `--supports-images false`
  everywhere — verify it executes). (3) Make the rc/Zed/Codex/etc writers emit
  `--supports-images true` whenever the capability fact is established, and the
  gap comment otherwise (never guess).
- **Test that must pass:** `a_model_that_reads_images_is_registered_as_taking_images`
  (already passes — the mechanism works in isolation) PLUS an end-to-end test
  where a provider does NOT declare `"vision"` in catalog but the media probe
  reads images → assert `--supports-images true` appears in the written rc/Zed
  config.
- **Related rule:** 38 (capability is probed, never hardcoded), 38a (registered
  only after a valid probe answer).

## X-003 — Media-probe discovery test failing; service.rs under concurrent fleet edit

- **Severity:** critical
- **Status:** open
- **Files:** `rust/crates/omega-agent-studio/src/service.rs`
- **Why it is not flawless:** The test
  `a_model_no_modality_answered_for_keeps_being_probed_on_every_cycle`
  panics with `"no models due for probing"` (`service.rs:3353`,
  `results.is_empty()`): for a brand-new model with no catalog vision entry, NO
  model-list probe happens at all, so the media probe never gets a chance to
  discover image capability. This is DIRECTLY the X-002 gap in production.
  `service.rs` mtime 2026-12-16 11:37 — the agent fleet is actively editing it
  (it appears in the live uncommitted diff alongside `bridge.rs`, `upstream.rs`,
  `load.rs`). Editing it now risks clobbering fleet work (rule 31).
- **Recommendation:** DO NOT touch `service.rs` until the fleet's current edit
  settles. Once stable, re-run the failing test; if `results.is_empty()` still
  holds for a new model, the model-list probe (not just media) is not reaching
  new models — fix `allowed_models`/`models_to_probe`/`probe_all_full` so every
  new model is probed and media-targeted. Then confirm image capability flows
  to `--supports-images true`.
- **Test that must pass:** `a_model_no_modality_answered_for_keeps_being_probed_on_every_cycle`
  AND `a_model_that_reads_images_is_registered_as_taking_images` both green in
  `cargo test -p omega-agent-studio --lib`.
- **Related rule:** 28 (fix ships with its test), 26 (hermetic tests), 31
  (re-read before edit; no clobber).

## X-004 — `omega-settings` fails to compile on Windows-msvc (cross-platform gap)

- **Severity:** major
- **Status:** fixed in source, awaiting fleet settle (do not edit — fleet active)
- **Files:** `rust/crates/omega-settings/src/platform.rs`
- **Why it was not flawless:** The Windows variant of
  `default_goose_providers_dir` called an undefined `getenv("APPDATA")` — it did
  not take a `getenv` parameter like its sibling
  `default_zed_settings_path`, so `cargo check --target x86_64-pc-windows-msvc`
  failed with `cannot find function \`getenv\``. The used functions
  (`paths::goose_providers_dir`, `paths::zed_settings_path`) already handle
  Windows via `app_data()`; `platform.rs` held dead duplicate helpers.
- **Recommendation:** Already applied: give both `platform.rs` variants the
  `getenv: &dyn Fn(&str) -> String` parameter (Unix ignores it), update the two
  unit tests to pass a no-op getenv, and make the Windows test assert the exact
  `AppData\Roaming\Block\goose\config\custom_providers` path. rustfmt-clean.
  Verify with `cargo check -p omega-settings --target x86_64-pc-windows-msvc
  --offline` and `cargo check -p omega-settings --target x86_64-apple-darwin`.
  (Note: `omega-settings` also has in-flight fleet errors
  `equal_fold`/`add`/`decode_software` in `decode.rs` — Windows-gated, fleet's
  own work; leave those to the fleet.)
- **Test that must pass:** `cargo check -p omega-settings --target
  x86_64-pc-windows-msvc --offline` clean (no `getenv` error); darwin/aarch64
  also clean.
- **Related rule:** 27 (both compile targets build on every commit), 54
  (nothing targets one machine), 6 (universal implementation).

## X-005 — AGENTS.md rule numbering corrupted by concurrent edits

- **Severity:** doc
- **Status:** open
- **Files:** `AGENTS.md`
- **Why it is not flawless:** The file now contains TWO rule 55s (bridge default
  + "instructions followed") and the "client's config directory" rule (old 56)
  lost its heading, leaving its body orphaned under rule 55. System-update
  diffs show renumbering (29→58, 55→57, new 56, new 59) but the middle is
  garbled: rule 55's body ends mid-sentence and rule 56's body is indented
  under it with no heading.
- **Recommendation:** Repair the structure: keep exactly one rule 55 (bridge
  default/token minting), one rule 56 (client config dir never an installation
  requirement, with its own heading), one rule 57 (instructions followed), one
  rule 58 (nothing committed less than asked), one rule 59 (MCP daemon-hosted).
  Do not merge two rules' bodies.
- **Test that must pass:** `AGENTS.md` parses as a clean sequential rule list;
  no duplicate rule numbers; every rule body has its own heading.
- **Related rule:** 23 (every behavioural instruction expounded here), 24 (docs
  describe what the code does today).

## X-006 — `DEPLOY-READINESS.md` referenced by rule 57 does not exist

- **Severity:** doc
- **Status:** open
- **Files:** `AGENTS.md` (rule 57 text), repo root
- **Why it is not flawless:** Rule 57 names "`DEPLOY-READINESS.md` gate that
  names every blocker before any swap", but `DEPLOY-READINESS.md` does not exist
  at the repo root (verified). A rule that points at a missing file is a doc
  defect (rule 24: docs describe what the code does today).
- **Recommendation:** Either create `DEPLOY-READINESS.md` naming the deploy
  blockers (gate green, release binary staged, single restart, health checks),
  or remove the citation from rule 57.
- **Test that must pass:** `ls DEPLOY-READINESS.md` exists OR rule 57 no longer
  cites it.
- **Related rule:** 24, 34 (live service replaced only when finished/proven).

---

## Resolutions

(none yet — first entries above are open)
