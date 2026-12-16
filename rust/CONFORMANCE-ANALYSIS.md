# Cross-implementation conformance: omega (Go) vs rust port

Audit of the HTTP bridge contract, the updater signature wire format, the
installer plan/unit output, and the release manifest. Each row is one
divergence found in the original 2026-12-10 audit; **"conformant" rows are
listed for completeness but are not counted.**

**Re-audited 2026-12-16 (doc-truth audit), read-only.** Every row was
re-checked against the current tree: **all 12 divergences are closed.** The
table below keeps the original finding (history) beside the verified current
state with its evidence. Note the standing rule: the Go binary is *not* the
reference (AGENTS.md rule 33) — a closed row here means the Rust port is
self-consistent with its contract documents, not that it matches Go byte for
byte.

## Divergence table

| # | Surface | Go behaviour | Rust behaviour at the 2026-12-10 audit | Current state (verified 2026-12-16) |
|---|---------|--------------|----------------|-----------|
| 1 | Bridge / routes | Serves `GET /v1/models`, `POST /v1/chat/completions`, `POST /v1/responses`, `POST /responses`, `POST /v1/messages`, `GET /v1beta/models`, `GET`+`POST /v1beta/models/{model}:generateContent`, `GET /healthz`, `GET /health` | Registered only `/healthz`, `/health`, `/v1/models`, `/v1/chat/completions`, `/v1/messages`; Responses and Gemini surfaces did not exist | **CLOSED** — all nine routes registered: `omega-bridge/src/server.rs:1123-1126` (`/v1/responses`, `/responses`, `/v1beta/models`), `:1118` (Gemini `{model}` paths incl. `:generateContent`), `responses_surface.rs` and `gemini.rs` carry the surfaces |
| 2 | Bridge / 404 envelope | Unknown path answers `{"error":"unknown path <path>","routes":[...]}` listing all 9 served paths, before auth | Same shape but `routes_json()` listed a phantom `/v1/healthz` and omitted Gemini/Responses; auth ran before routing | **CLOSED** — `routes_json()` lists exactly the nine served paths (`server.rs:2113-2119`); the known-path 404 is answered before the `authorized` check (`server.rs:1128-1141`) |
| 3 | Bridge / status codes | Oversized request body (> 32 MiB) answers 413 on every surface | No 413 anywhere; 64 MiB cap, short body closed the connection | **CLOSED** — `server.rs:1084` answers `413 {"error":"request body too large"}`; the Gemini surface applies the same cap (`gemini.rs:885-888`) |
| 4 | Bridge / status codes | chat/Messages proxy upstream and relay the upstream status | Both always answered 503 "no eligible account"; no upstream transport existed | **CLOSED** — real transport in `upstream.rs` (ureq agent, `:223-226`), status/headers/body relayed, per-(account,model) bench, 15 s short stand-down, `omega_upstream_model` annotation |
| 5 | Bridge / error envelopes | Health: `{"status":"ok","models":N}` | Health: `{"status":"ok"}`, no `models` | **CLOSED** — `server.rs:1116` answers `{"status":"ok","models":N}` |
| 6 | Bridge / error envelopes | 405: `{"error":"POST required"}` + `Allow: POST`; Responses uses its own envelope | All surfaces: `{"error":"method not allowed"}` | **CLOSED** — `server.rs:2082-2088` answers `POST required` with `Allow`, and the Responses surface uses the Responses error envelope (`post_only(..., true)` at `:1160-1162`) |
| 7 | Bridge / auth sources | Headers plus `?key` — but **only** on `/v1beta/*` | Headers only; `?key` never accepted | **CLOSED** — `server.rs:1296` accepts the query credential only on `/v1beta/` paths; test at `:2537` pins `/v1beta/models?key=tok` |
| 8 | Updater / signature wire format | `"omega release signature v1\n" + "key: …" + "sig: …"`; raw 32-byte keys accepted untrimmed, base64 text trimmed | Identical; known-answer test proves cross-verification | **CONFORMANT** (unchanged) — `omega-updater/src/sign.rs` + the KAT test |
| 9 | Installer / Linux unit file | `ProtectKernelTunables=true` | `ProtectKerninguables=true` (typo) | **CLOSED** — `omega-installer/src/lib.rs:522` spells `ProtectKernelTunables=true` |
| 10 | Installer / Linux sync unit | No PATH line | Extra `Environment=PATH=…` line | **CLOSED** — `sync_unit_content` (`lib.rs:806`) emits no PATH line; the service unit's PATH line is the contract's (`INSTALLER-CONTRACT.md` §6) |
| 11 | Installer / identity block | `User=`/`Group=`/`Environment=HOME=`/`Environment=XDG_CONFIG_HOME=` (system scope); omitted (user scope) | Identical | **CONFORMANT** (unchanged) — `unit_identity` at `lib.rs:311` |
| 12 | Installer / probing flags & timer | `OMEGA_PROBING_ENABLED=false` (service), `true` (sync); timer `OnBootSec=2min`, `OnUnitActiveSec=30min`, `Persistent=true` | Identical | **CONFORMANT** (unchanged) |
| 13 | Installer / platforms | Linux units + macOS plists + Windows `sc.exe`/schtasks | Linux only; macOS/Windows plans did not exist | **CLOSED** — `install_plan` dispatches all three (`lib.rs:271-281`): `linux_install_plan` (:595), `darwin_install_plan` (:1042), `windows_install_plan` (:1313), with uninstall plans and 23 tests incl. the darwin/windows invariants |
| 14 | Release manifest / envelope | `built_by = version.String()` | `built_by` = raw `-version` flag | **CLOSED** — `omega-cmd-release-manifest/src/main.rs:120` sets `built_by: Some(omega_version::string())` |
| 15 | Release manifest / envelope | `notes` always emitted (`""` when absent) | `notes` omitted when absent | **CLOSED** — `notes` is always `Some(…)` (`main.rs:119`) and the renderer applies Go's `omitempty` rule where Go applies it (comment at `:115-118`) |

## Count

**12 divergences at the 2026-12-10 audit; 0 open as of the 2026-12-16
re-audit.** Rows 8, 11, 12 were conformant from the start and are not counted.

Notes: the installer identity block, probing flags, and timer contents match
Go byte for byte except for the two unit-file rows above; the manifest
sidecar (`<sha256>  <name>\n`), archive name parsing
(`omega_<ver>_<os>_<arch>.tar.gz|zip`), second-precision `published_at`, and
key order all match. The updater signature format is fully interoperable
(cross-verification KAT present).