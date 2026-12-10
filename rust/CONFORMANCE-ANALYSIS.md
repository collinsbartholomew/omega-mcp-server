# Cross-implementation conformance: omega (Go) vs rust port

Audit of the HTTP bridge contract, the updater signature wire format, the
installer plan/unit output, and the release manifest. Each row is one
divergence; "conformant" rows are listed for completeness but are not counted.

## Divergence table

| # | Surface | Go behaviour | Rust behaviour | Fix owner |
|---|---------|--------------|----------------|-----------|
| 1 | Bridge / routes | Serves `GET /v1/models`, `POST /v1/chat/completions`, `POST /v1/responses`, `POST /responses`, `POST /v1/messages`, `GET /v1beta/models`, `GET`+`POST /v1beta/models/{model}:generateContent`, `GET /healthz`, `GET /health` | Registers only `/healthz`, `/health`, `/v1/models`, `/v1/chat/completions`, `/v1/messages`. The Responses surface (`/v1/responses`, `/responses`) and the Gemini surface (`/v1beta/models`, `/v1beta/models/{model}:generateContent`) do not exist | `rust/crates/omega-bridge` |
| 2 | Bridge / 404 envelope | Unknown path answers `{"error":"unknown path <path>","routes":[...]}` listing all 9 served paths (incl. `/healthz`, `/health`); the handler runs before auth, so no credential is needed | Same envelope shape, but `routes_json()` lists `["/v1/models","/v1/chat/completions","/v1/messages","/v1/healthz"]` — contains the unserved phantom `/v1/healthz` and omits the Gemini/Responses routes; auth is checked *before* routing, so an unknown path without credentials answers 401 instead of the route-list 404 | `rust/crates/omega-bridge` |
| 3 | Bridge / status codes | Oversized request body (> 32 MiB) answers 413 on every surface | No 413 anywhere: `read_request` caps at 64 MiB and a short body fails `read_exact`, closing the connection with no response | `rust/crates/omega-bridge` |
| 4 | Bridge / status codes | `/v1/chat/completions` and `/v1/messages` proxy upstream and relay the upstream status (200 OK, provider error statuses; Anthropic folds empty-body 500 to 502) | Both always answer 503 `"no eligible account"` once a model resolves — there is no upstream transport at all (port stops at the M4 boundary), so upstream statuses can never reach the client | `rust/crates/omega-bridge` |
| 5 | Bridge / error envelopes | Health: `{"status":"ok","models":N}` | Health: `{"status":"ok"}` — the `models` field is missing | `rust/crates/omega-bridge` |
| 6 | Bridge / error envelopes | 405 on POST surfaces: chat/Messages `{"error":"POST required"}` + `Allow: POST`; Responses surface uses the Responses error envelope | All POST surfaces: `{"error":"method not allowed"}` + `Allow: POST`; the Responses 405 envelope is moot because the route is missing | `rust/crates/omega-bridge` |
| 7 | Bridge / auth sources | Headers: `Authorization: Bearer`, `x-goog-api-key`, `x-api-key`; plus `?key` query — but **only** on `/v1beta/*` (Gemini) paths | Headers only; the query credential is never accepted (a test asserts `/v1beta/models?key=tok` → 401) | `rust/crates/omega-bridge` |
| 8 | Updater / signature wire format | `"omega release signature v1\n" + "key: <b64(SHA-256[:8] of pubkey)> + "sig: <b64(64-byte ed25519 sig)>"; raw 32-byte keys accepted untrimmed, base64 text trimmed | Identical format; a known-answer test proves a Go-made signature verifies with the Rust curve and the Rust writer's output round-trips | none — conformant |
| 9 | Installer / Linux unit file | `ProtectKernelTunables=true` | `ProtectKerninguables=true` — not byte-for-byte (typo) | `rust/crates/omega-installer` |
| 10 | Installer / Linux sync unit | No PATH line | Extra `Environment=PATH=/usr/local/bin:/usr/bin:/bin` — not byte-for-byte | `rust/crates/omega-installer` |
| 11 | Installer / identity block | `User=`/`Group=`/`Environment=HOME=`/`Environment=XDG_CONFIG_HOME=` (system scope); omitted (user scope) | Identical | — |
| 12 | Installer / probing flags & timer | `OMEGA_PROBING_ENABLED=false` (service), `true` (sync); timer `OnBootSec=2min`, `OnUnitActiveSec=30min`, `Persistent=true` | Identical | — |
| 13 | Installer / platforms | Linux systemd units + macOS launchd plists (`plan_darwin.go`) + Windows `sc.exe` service / scheduled task / Add-Remove-Programs (`plan_windows.go`) | Linux only: `install_plan` is `#[cfg(target_os = "linux")]`; macOS and Windows plans do not exist | `rust/crates/omega-installer` |
| 14 | Release manifest / envelope | `built_by = version.String()` → `"1.4.2 (<commit>, <rfc3339>)"` | `built_by` = the `-version` flag string only (e.g. `"1.4.0"`); commit/date are dropped | `rust/crates/omega-cmd-release-manifest` |
| 15 | Release manifest / envelope | `notes` always emitted (`""` when absent) | `notes` omitted entirely when absent | `rust/crates/omega-cmd-release-manifest` |

Rows 8, 11, 12 are conformant and are not counted.

## Count

**12 divergences** (rows 1–7 bridge, rows 9–10 and 13 installer, rows 14–15 release manifest).

Notes: the installer identity block, probing flags, and timer contents match Go byte for byte except for the two unit-file rows above; the manifest sidecar (`<sha256>  <name>\n`), archive name parsing (`omega_<ver>_<os>_<arch>.tar.gz|zip`), second-precision `published_at`, and key order all match. The updater signature format is fully interoperable (cross-verification KAT present).
