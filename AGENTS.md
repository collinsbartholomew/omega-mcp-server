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
   `docs/RELEASE-PLAYBOOK.md`. A restart that lands while the periodic sync
   holds the cycle lock binds the bridge **before** the lock and waits for it,
   so the bridge keeps serving through the wait instead of the unit
   crash-looping every five seconds with the bridge down in each window; a
   second daemon still fails fast on the bridge's port. *Enforced by:*
   `acquireLockWait` in the `run` path of `cli.go`, `lock_integration_test.go`.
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
    upstream call uses the provider's own id. **The served id carries the
    upstream id in full, nested when the upstream is nested** (NVIDIA hosts
    other providers' models, so `nvidia/moonshotai/kimi-k3.1-pro` and
    `nvidia/bigcode/starcoder2-15b` are correct two-slash ids; a plain
    upstream id keeps one slash). **Resolution accepts the full served id and
    the upstream's full provider id** (Go's two resolve passes): a client
    configured with the provider's own id, `moonshotai/kimi-k3.1-pro`, reaches
    the same entry and the upstream call carries the provider's id. A
    collapsed last segment (`kimi-k3.1-pro`) is not an id anything emits and
    answers 404 with the served list.
14. **Rotate until limits, then bench and continue.** An account that answers
    an overload status stands down for the short bench (15 s) and the rotation
    continues; a plain 500 benches the same short way and never doubles the
    rotation. **The bench is scoped to the (account, model) pair, never the
    whole account**: the upstreams limit per model, so one model's limit leaves
    that account serving every other model and every other account serving
    that model; a model no account is currently benched for is never reported
    unavailable. *Enforced by:* `isProviderTrouble`, `shortStandDown` in
    `bridge.go`, tested in `surface_test.go` (per-account bench today); the
    per-pair scope is the Rust port's `omega-bridge` rotation surface.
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
58. **Nothing is committed that is less than the prompt asked for**, and
    nothing is pushed that was not verified running on the live system.
    *(Renumbered from 29 on 2026-12-16 by the doc-truth audit: this rule was
    duplicated as "29" alongside the work-division rule 29 below. Every
    cross-reference to "rule 29" in the prompt record means the work-division
    rule, which keeps its number.)*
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
    *Enforced by:* the port's acceptance gate (`rust/verify-port.sh`: fmt,
    clippy at zero, build, the whole hermetic suite, and the contract documents
    present). **The Go binary is not a reference**: it carries implementations
    the operator has recorded as wrong, so byte-parity with it is not a gate and
    the Go comparison is a divergence report that must be explained, not a
    pass/fail test.

## Safety-of-the-running-system rules (the operator's standing instruction)

34. **The live service is replaced only when the work is finished and proven.**
    Nothing is deployed, restarted or swapped while the port is incomplete:
    "update the running service" prompts in the prompt history are scoped to
    the moment the port is production-ready, not to the moment a fix lands.
    Until then the work is build-and-test only. *Standing instruction from the
    operator, recorded here so no agent acts on a stale deploy prompt.*
35. **Never run a command that stops the running service without restarting it
    in the same run.** A stop that is not immediately followed by a start takes
    the operator's own session offline, so the pattern is forbidden outright;
    where a restart is genuinely required it is a single short one. *Enforced
    by:* the install ordering rule 3, and the acquireLockWait path in `cli.go`.
36. **Startup is instant.** Neither the daemon nor the MCP server may sleep,
    poll for a fixed delay, or wait before binding its socket; a bridge that
    binds slowly makes every client's model list hang, and an update that
    pauses the agent takes the operator's session down with it. *Enforced by:*
    the bridge binding before the cycle lock, and the absence of `sleep` in any
    startup path.
37. **Resources are capped.** No build, probe or sweep may be allowed to use
    enough memory to crash the operator's machine: builds are bounded, the
    daemon's memory ceiling is part of the unit file, and a concurrency
    experiment that overflows the host is a failure, not a side effect.

## Correctness-by-construction rules

38. **Capability is probed, never hardcoded.** Whether a model accepts image,
    video or audio input, whether it is free, what its context window is and
    what reasoning effort it supports are all discovered by probing before
    registration. A hand-written table of model names, categories or
    capabilities is a bug, not a shortcut. *Enforced by:* the probe path in
    `internal/autosvc/probe.go` and its Rust counterpart.
38a. **A model is registered only after it answers a probe with a valid
    message.** The operator's rule, verbatim: "before a model is ever
    registered that it must respond to a probe with a valid message as a
    response". A 200-with-an-error-body, a silent 200, a 429, a 404, a 400 and
    a timeout are all "did not answer validly"; only a completion registers a
    model, and a model the provider stopped serving (`Dead`, `NotRouted`) is
    never registered on a later cycle until one answers. A condition about the
    ACCOUNT or the ENDPOINT (a rate limit, a busy queue, a credential refusal,
    an unprobed cycle) stands a registration an earlier probe established by —
    that is the asymmetry: entry requires a valid answer, and only a valid
    answer re-opens it. *Enforced by:* `capability::probe_registers`
    (`rust/crates/omega-agent-studio/src/capability.rs`), consulted per model by
    `service.rs`'s registration fold.
39. **No hardcoded model, provider or config entries.** Models, providers,
    families, endpoints and config entries are data (settings entries), never
    literal values in code. A provider family is a settings entry, a model is a
    discovered record, a client's config path is resolved per platform.
    *Enforced by:* rule 8, restated here because the port violated it
    repeatedly.*
40. **The tool never rewrites what it does not own.** A client's unrelated
    custom settings, and the user's own models and providers, are untouched;
    only entries the tool manages are written, and only when they are stale.
41. **Limits are per model, and rotation is per family.** An upstream that
    limits one model benches that (account, model) pair and leaves the account
    serving every other model, and every other account serving that one.
    Requests spread evenly across the accounts of the same provider family; the
    tool never routes a model to a different family to dodge a limit.
    *Enforced by:* the bench scope and `noteFailure`/`noteModelFailure` pair.
42. **A busy or overloaded provider is waited out, not propagated.** A queue
    full, a rate limit or a 5xx is retried or benched for the short interval and
    the rotation continues; the client never sees a hard failure for a
    condition that a five-second wait would have cleared. The operator's
    2026-12-17 instruction sharpened the rate-limit half: a pair-scoped 429
    that time clears is a GATE (his measurement: it opens in under five
    seconds), so the request is **queued** for it — bounded by
    `bridge.limit_queue` (the deadline), `bridge.limit_queue_capacity` (how
    many requests may wait at once; past it the rotation path answers at once)
    and `bridge.limit_queue_retries` (the re-offer bound, so a provider that
    keeps refusing cannot make the bridge burn unbounded calls, rule 16) — and
    a HARD BLOCK (the operator clears it: a spend cap, an exhausted account) is
    never queued: it becomes the blocked record with the operator's action and
    destination. *Enforced by:* `upstream::throttle_gate` and the queue arm of
    `Server::forward_chat` (`rust/crates/omega-bridge/src/server.rs`), each shape
    asserted in that module's tests.
43. **Every error message names the real cause.** A "no eligible account"
    answer that does not say which account, which limit and until when is a
    defect: the operator cannot act on it and neither can the client.
44. **All available providers are populated into every software's config.**
    A client config that is missing providers the tool manages is incomplete
    work, on every platform and for every client, not just the first one built.
45. **Env naming is a convention the tool reads, not a value it invents.** Keys
    live in the user's shell environment as `<PROVIDER>_AGENT_<n>`, and the tool
    discovers, numbers, validates and refreshes them on every platform; a
    broken or absent key degrades that one account and never fails the run.
46. **The user can turn every part of the tool off.** The MCP server, the
    probing, the model registration, the key rotation and the writers are all
    configurable; defaults stay in force until the user changes them, and a
    fresh config can always be generated from the defaults through the tool.
47. **Sessions that break are detectable and recoverable.** A client session
    that carries an unprocessable entity or a broken tool-call payload is
    repairable in place, and the daemon can find such sessions on the host and
    fix them without touching live connections.
48. **Follow every prompt, one by one, and check each against the current
    scope.** The prompt history is a checklist. A prompt is not "done" because a
    similar feature exists: it is done when its instruction is verifiably
    implemented. Where a prompt contradicts the current scope (a deploy prompt
    while the port is incomplete, a restart prompt that would take the running
    service down), the contradiction is resolved in favour of the safety rules
    above and recorded, not followed blindly. *Enforced by:* `TOTAL-PROMPTS.MD`
    as the deduplicated instruction source, and `PROMPT-BACKLOG.md` tracking
    each one to done.
49. **Keep the todo and the docs true as the work moves.** Every new
    instruction is appended to the todo and to this file in the same commit as
    its implementation, and every behavioural instruction in the prompt history
    is expounded into a rule here. A todo entry is never deleted before the
    work is done. *Enforced by:* rules 23 and 24, restated for the fleet.*
50. **Tools of the same kind must have the same topology.** Every software
    config, every provider, every platform and every model class is handled by
    the same code path unless a genuine uniqueness case forces a branch, and
    that case is documented where it is. *Enforced by:* rule 6, restated as the
    review test the port must pass.*
54. **Nothing in this port targets one machine, and nothing may.** Every
    feature, every path and every test is cross-platform by construction: a
    Linux-only assumption in the code, a machine-specific absolute path in a
    test, or a `cfg` that quietly changes behaviour rather than selecting a
    platform primitive is a defect — including when it works on the
    operator's box. A test that only passes on the author's machine is skipped,
    not merged (rule 26 restated), and the cross-compiled targets are part of
    the gate (rule 27). *Enforced by:* `rust/verify-port.sh`'s cross-target
    check and the AGENTS.md rules it names.*
55. **The bridge is on by default, and its token is minted, not demanded.**
    The bridge ships enabled (loopback, port 8091) because it is the default
    routing for every client. When it is enabled and no auth token is set,
    the settings loader mints a random one and pins it in the settings file on
    first load, so the daemon, the sync, the writers and every client serve
    and join the same bridge with no operator setup step. A token set in the
    file or by the environment always wins; the minted token never travels in
    a URL query string (rule 15). *Enforced by:* `ensure_bridge_token` in
    `omega-settings`' `load` and the `bridge.enabled` default in `defaults.rs`;
    the relaxed `bridge.auth_token` validation in `validate.rs`.*

57. **The operator's instructions are followed, not reinterpreted.** Every
    instruction the operator gives is executed as stated. Where an instruction
    collides with a safety rule, the collision is surfaced to the operator
    BEFORE acting, not resolved silently in either direction, and the choice is
    theirs. A deploy prompt is not a prompt to skip the readiness gate, and a
    "do it instantly" is not a licence to leave the running service stopped.
    The failure this rule exists for is recorded: an install run that stopped
    the live service, timed out on the stop, and left the unit crash-looping
    while an orphaned process held the port — a state the operator had to repair
    with another agent. *Enforced by:* rules 34, 35 and 53, and the
    `DEPLOY-READINESS.md` gate that names every blocker before any swap.*

56. **A client's config directory is never an installation requirement.**
    `~/.config/crush` and every other client config directory are that
    software's config directory: the tool writes into them as a client writer
    and only the entries it manages, but the installer must not whitelist,
    create or require any of them. The daemon and recovery units carry
    `ProtectSystem=full` and a `ReadWritePaths` list naming only the tool's own
    state and config, so the client writers work on every host and the
    installation never treats one client's directory as a first-class
    requirement of the project. *Enforced by:* `SERVICE_UNIT` /
    `CONFIG_RECOVERY_UNIT` in `omega-installer`'s `lib.rs` and the unit-content
    test in the same crate.*

51. **The status corpus exists to serve the operator, not the archive.** The
    per-provider and per-software status and behaviour research is not
    documentation for its own sake: it is the knowledge base behind a single
    central MCP/plugin surface that handles every in-software operation. When
    something goes wrong, that surface must tell the operator, in real time,
    what is actually wrong and how they may fix it; where the tool can fix it,
    the tool fixes it, and recovers the agent from the condition; where the
    condition is genuinely the operator's to clear — a subscription, a
    GUI-only marketplace install, an account-side ban — the surface must say
    so explicitly and name the exact action and destination rather than
    reporting a failure with no route out. A status that is documented but not
    reachable from that surface is an unfinished requirement.
    *Enforced by:* the status corpus that exists — `rust/docs/providers/**`
    (100 families) and `rust/docs/software/**` (42 clients), synthesised by
    `rust/verify/research/SOFTWARE-REPAIR-SURFACE.md` and the recovery registry
    in `rust/crates/omega-agent-studio/src/recovery/` — and the central MCP surface
    in `rust/crates/omega-agent-studio/src/bridgemcp.rs` as the delivery mechanism.
    *(The 2026-12-16 doc-truth audit removed a citation to
    `rust/verify/research/ACTIONABLE-STATUS-TABLE.md`, a file that was never
    written; the corpus named here is the one that exists.)*
52. **A repair never consumes the only copy of the evidence, and never writes
    an artifact it has not first proven it can parse.** Every recovery path
    snapshots before it acts and re-reads and re-validates after, and automatic
    repair is licensed only by the client's own documented behaviour that
    preserves evidence. Anything touching credentials, trust artifacts,
    session databases or irreversible state stays user-toggled. Several
    documented clients destroy the evidence by design (goose and Void), and a
    repair that follows them blindly loses the only copy of what was wrong.
    *Enforced by:* `rust/verify/research/RECOVERY-REGISTRY-DESIGN.md` as the
    contract, and the recovery registry on top of the writers' existing
    `backup_and_write` and `recover.rs`'s `.bak` revert.*
53. **Resources are capped at every turn, not only at build time.** No build,
    probe, sweep or dispatch runs while the host is under heavy load: check
    the load average and the available memory before starting one, and stop
    one that is already running when the load climbs. The standing instruction
    from the operator is that resource use must be capped *all the time*, and
    rule 37's build-time bound is a special case of this rather than the whole
    of it. *Enforced by:* the standing operator instruction itself — the
    in-code load/memory check this rule names **does not exist yet** in either
    tree (verified 2026-12-16: zero `loadavg`/load-average hits across
    `rust/crates` and `omega/internal`); it is a named code gap
    (`rust/verify/audit/DOC-TRUTH-AUDIT.md` CD-6), not a mechanism to point
    at.*
59. **The MCP surface is daemon-hosted, and a client-launched instance serves
    its own stdio.** The daemon binds the MCP port and hosts the one instance
    for its whole life, so every client's `bridge mcp` joins a long-lived
    surface instead of starting one that dies with its launcher — the lifetime
    defect that made the first agent's MCP calls hang. With no daemon running,
    the client-launched instance serves the launching client's own stdin/stdout
    beside its TCP accept loop, so a standalone `bridge mcp` answers its
    launcher. *Enforced by:* `start_mcp_surface`/`StartedMcp` and
    `serve_launcher_stdio` in `rust/crates/omega-agent-studio/src/bridgemcp.rs`,
    wired beside `start_bridge` in the daemon's `run` path; ruled by the
    operator 2026-12-16 (DISPUTED.MD X-001). A documented uniqueness case
    against Go's per-client stdio server (rule 6): the shared instance is what
    lets one catalog and rotation state serve every client.*
