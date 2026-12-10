# AGENTS.md

Every direct behavioural instruction from the project's prompt history (see
`PROMPTS.MD`), expounded into the rule a contributor must follow here. Where a
rule is enforced by code, the enforcement is named. This file is normative: a
change that violates a rule below is wrong even if its tests pass.

## Deployment and service rules

1. **The daemon is a system-tied service, never a session one.** It installs as
   `omega-auto-services.service` (+ `-sync.timer` + `-config-recovery.service`),
   not a user unit and not a tmux/session process. A user-scope install exists
   only as `--user` for machines without root.
   *Enforced by:* `internal/installer/plan_linux.go` (systemd units), tested in
   `installer_test.go`.
2. **Never stop the service unnecessarily.** Restarts are allowed only to
   install a new binary or a config change that requires one; every restart
   must be a single, short one.
3. **Install atomically, restart in under 5 seconds.** The order is
   **build → stop → install → start**: the new binary is written to its final
   path *before* the stop (a `.omega-<name>.new` sibling, then `mv`), so the
   window the service is down is one stop+start. Measured cost: ~1-2 s.
   *Enforced by:* the Makefile `install` target and the deploy procedure in
   `docs/RELEASE-PLAYBOOK.md`.
4. **The tool lives system-wide.** The Makefile default `INSTALL_DIR` is
   `$HOME/.local/bin` (via `PREFIX ?= $(HOME)/.local`, `BINDIR ?= $(PREFIX)/bin`,
   Makefile:24), so an unqualified `make install` lands in the invoking user's
   home, not `/usr/bin`. Installing to `/usr/bin` (Linux), `C:\Program Files\Omega`
   (Windows), or `/usr/local/bin` (macOS) requires an explicit `PREFIX=/usr` (or
   equivalent) override; a build that only installs into the invoking user's home
   without that override has not shipped system-wide.
5. **The binary must never run as root while managing the operator's files.**
   The unit carries `User=`/`Group=` (Linux), `UserName` (macOS LaunchDaemon),
   and the service environment (Windows), all resolved from the installing
   operator. *Enforced by:* `unitIdentity` in `plan_linux.go:88` (Linux `User=`/`Group=`/`Environment=`),
   the plist `EnvironmentVariables`/`UserName` in `plan_darwin.go`, and
   `serviceEnvironment` in `plan_windows.go` (Windows).

## Implementation rules

6. **Every implementation must be universal** - not model-specific, not
   provider-specific, not client-specific - unless a genuine uniqueness case
   forces otherwise (then it must be documented where it is). A fix that
   hardcodes one provider's id, one model's behaviour, or one client's config
   is a bug. *Enforced by review;* examples of the rule in force: the catalog's
   generic `:free` suffix handling, the generic rotation, the shared config
   writers.
7. **The same feature must exist on every desktop platform.** Linux, macOS and
   Windows all get: the daemon unit, the periodic sync schedule, the identity
   environment, the config writers, the packages, and the tests. What is done
   on one must be done on all. *Enforced by:* `plan_linux.go`/`plan_darwin.go`/
   `plan_windows.go` each carrying the same invariants, and the cross-GOOS
   build gate.
8. **Providers and models are data, not code.** A new provider family is a
   settings entry (`providers.families`), not a new branch. A new model is
   discovered by probing, not hardcoded.
9. **Write files with the editor tools, not shell heredocs.** Every file in
   this repository is created or edited with the `write`/`edit` tools so the
   content is reviewable and exact; heredocs are not used.
10. **Ship end-to-end.** A feature is not done at the function: wire the CLI,
    the settings, the writers, the tests, and the docs, then commit.

## Bridge and API behaviour

11. **The bridge answers; it never fails silently.** Unknown paths answer a
    JSON error envelope with the route list, wrong methods answer 405 with
    `Allow`, oversized bodies answer 413, and an upstream failure is relayed as
    a bridge-owned error. *Enforced by:* `bridgeRoutes`, `postOnly`,
    `handleNotFound`, `relayUpstreamBody` in `internal/bridge/bridge.go`.
12. **A model the bridge has served before is "known but not served right
    now"** (a retryable 503), and only a never-served model is a 404 with the
    closest served ids. *Enforced by:* the roster (`SeenAt`/`mergeRoster`) and
    `unknownModelMessage`.
13. **The served id carries exactly one family prefix; `Model` keeps the full id
    the provider accepts.** A bare client id resolves to the entry, but the
    upstream call uses the provider's own id.
14. **Rotate until limits, then bench and continue.** An account that answers
    an overload status stands down for the short bench (15 s) and the rotation
    continues; a plain 500 benches the same short way and never doubles the
    rotation. *Enforced by:* `isProviderTrouble`, `shortStandDown` in
    `bridge.go`, tested in `surface_test.go`.
15. **The auth token never travels in a URL query string except on the Gemini
    surface**, whose contract requires `?key=`. Tokens in URLs land in logs,
    history and crash reports.
16. **Never burn a provider call on a request the bridge can reject itself.**
    Malformed bodies, invalid conversations and unknown models are answered
    before any upstream call. *Enforced by:* `prepareChat`,
    `validateChatMessages`.
17. **Tell the truth about what was served.** A provider that answers with a
    different model than requested is annotated (`omega_upstream_model`) and
    logged, never passed off silently.

## Release and update rules

18. **Every release artifact is signed.** Ed25519 detached signatures travel
    beside every archive, package and manifest; a checksum alone cannot
    authenticate a release. *Enforced by:* `internal/updater/sign.go`,
    `update sign`, and verification inside `updater.Apply`.
19. **The daemon verifies before it applies.** A release whose signature does
    not match the pinned `update.public_key` is refused before anything is
    written.
20. **Pin the public key in the live settings after every release**
    (`update.public_key`), so the next update verifies.
21. **Native packages are part of every release**: `.deb`, `.rpm`, a Homebrew
    formula, plus the platform archives. Maintainer scripts enable the units
    the package actually ships. *Enforced by:* `internal/packaging`, with
    `TestDebMaintainerScriptsLiveInControl` guarding the archive layout.

## Documentation and history rules

22. **PROMPTS.MD is the record of intent**; it is append-only history and is
    never rewritten. New prompts are recovered into it, deduplicated.
23. **Every behavioural instruction in this file came from a prompt**; when a
    prompt states a new standing rule, add it here in the same commit that
    implements it.
24. **Docs describe what the code does today.** The implementation log, the
    release playbook and the setup guides are updated in the same commit as the
    behaviour they document; a doc that claims a mechanism the code no longer
    has is a bug (see the coverage reports in `omega/docs/`).
25. **Audit findings are fixed, not just filed.** A defect a live audit proves
    is fixed in the same build/deploy/restart loop as the feature work.

## Testing rules

26. **Tests run hermetic:** no absolute paths from a developer machine, no
    dependency on a prebuilt `bin/`, no network, no shared state. A test that
    only passes on the author's machine is skipped, not merged.
27. **Both compile targets build on every commit**: `go build ./...` and
    `GOOS=windows go build ./...`, plus the other desktop GOOS values.
28. **The fix for a defect ships with the test that would have caught it.**
29. **Nothing is committed that is less than the prompt asked for**, and
    nothing is pushed that was not verified running on the live system.
## Work-division rules (standing instruction from the operator)

29. **Every task goes to an agent; the operator's assistant never carries a
    task alone.** The permanent implementer roster is fixed: **4x step-5-preview,
    4x inkling-2-small, 4x inkling-2-mini**. Codebase analysis is a separate
    roster: **3x laguna-xs-2.1 and 3x nemotron-3.5-super**. mistral-large-4 is
    excluded from both. A task arriving is dispatched, not absorbed, and an
    agent that fails on an upstream error is resumed rather than taken over.
    *Enforced by:* the dispatch rule in every task session.
30. **Every task must go as fast as possible.** Work is divided so no agent
    holds a serial dependency the fleet could parallelise, and each agent is
    told to work in small steps and compile after each one.
31. **Agents write repo files only with the environment's tools** (the
    write/edit tools, never heredocs, cat, python or sed for repo files), and
    **re-read a file before every edit** so a newer state is never overwritten.
    This rule exists because concurrent writes did clobber each other before it
    was written down.
32. **Write files with the editor tools, not shell heredocs.** Every file in
    this repository is created or edited with the `write`/`edit` tools so the
    content is reviewable and exact; heredocs are not used. (Restated from the
    prompt history as the fleet-wide rule it turned out to be.)
33. **No stub implementations.** Every module the port lands is complete and
    ready for the next build: a function either does what its Go counterpart
    does or it is not written, a binary either runs its commands or it is not
    claimed ported, and a feature either works end-to-end or it is named in the
    plan as out of scope with the reason. "Documented seam" is not a
    completion. Where the Go code's behaviour needs a dependency the workspace
    does not have yet (a TLS-capable HTTP client, for example), the dependency
    is added and the path finished rather than left with a doc comment.
    *Enforced by:* the port's acceptance gate (cargo build, cargo test, cargo
    clippy at zero) plus the parity harness against the Go binary.
