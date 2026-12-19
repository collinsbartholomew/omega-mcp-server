//! llm_vscode.rs — llm-vscode: a VS Code extension over the `llm-ls` language
//! server, whose entire configuration surface is the host editor's settings.
//!
//! ## What the client is
//!
//! `llm-vscode` is the HuggingFace completion extension (Apache-2.0,
//! github.com/huggingface/llm-vscode, plus its LSP backend
//! github.com/huggingface/llm-ls; both read 2026-12-13). It has **no config file
//! of its own**: every setting is a VS Code configuration property under the
//! `llm.*` namespace, read with `vscode.workspace.getConfiguration("llm")` and
//! stored by the host in the user-settings JSON
//! (`llm-vscode/behaviours.md:21`). Its API token never touches that file: it
//! lives in VS Code's secret storage under the key `apiToken`
//! (`llm-vscode/behaviours.md:49`). It has no MCP surface in either repository
//! (`llm-vscode/behaviours.md:86`), which is why this client declares no
//! `PLUGIN-MCP-BROKEN` and why the daemon manages no key in its settings at
//! all — there is nothing for `omega` to write.
//!
//! ## The two vocabularies, kept apart
//!
//! **Provider vocabulary — status codes.** The upstream model endpoint answers:
//! HF Inference API throttling, the PRO-tier rate limit, an OpenAI-compatible
//! server's 401/402/413/422. llm-ls maps **no** HTTP status at all —
//! `parse_generations` reads the response *body* ("a non-2xx with an
//! `{"error": …}` body is reported as that error message, and any other non-2xx
//! surfaces as `serde json error: {0}`", `llm-vscode/status-codes.md:75`). So a
//! provider's quota wall, payload rejection or auth denial arrives at the
//! operator as an *opaque relayed body*, indistinguishable on its face from a
//! client bug. That is exactly why this adapter declares the provider classes
//! (`PROVIDER-ENDPOINT-DEAD`, `PROVIDER-QUOTA-EXHAUSTED`) against this client
//! and never phrases them as a crash: the tool is the only alarm that can tell
//! the operator *which side* failed, and the destination it names is the one the
//! client's own warning text names — `Llm: Login`, or
//! `https://huggingface.co/pricing#pro` (`llm-vscode/behaviours.md:53-54`).
//!
//! **Software vocabulary — runtime blocks, crashes, errors.** Everything the
//! extension and its language server do to themselves: the LSP failing to
//! spawn, the state database corrupting, a truncated settings write, a token
//! that cannot become a header, the `llm-ls` process panicking on a socket
//! bind. Those are this file's whole content, and none of them is ever reported
//! as though the operator needed to buy a subscription.
//!
//! ## The three artifacts, resolved per platform
//!
//! | id | path (Linux / macOS / Windows) | shape | why |
//! | --- | --- | --- | --- |
//! | `settings` | `.config/Code/User/settings.json` / `Library/Application Support/Code/User/settings.json` / `AppData/Roaming/Code/User/settings.json` | [`Shape::IdeProperty`] | the host's own settings blob, shared with every other extension |
//! | `state` | `…/Code/User/globalStorage/state.vscdb` | [`Shape::Sqlite`] | the extension's persisted state, in the host's global store |
//! | `token` | `.cache/huggingface/token` | [`Shape::SecretStore`] | the documented on-disk token source |
//!
//! There is no `cfg(windows)` branch in this module beyond the one
//! `chatbox_config_path` set the precedent for: the caller supplies the
//! platform's already-resolved `home` and a `macos` flag, so every variant is
//! provable on whichever host compiles it (rule 54 — an absolute path from any
//! one machine is never written down, and an empty home resolves to nothing
//! rather than to a relative path in the working directory).
//!
//! ## Why nothing here self-heals, and why the settings file is never written
//!
//! Rule 40: the tool only ever writes entries it manages, and only when stale.
//! For this client it manages **nothing** — there is no MCP registration to
//! write (`clients.rs`, the `llm-vscode` row: "MCP is not supported by this
//! extension") and no provider block. The settings artifact is therefore
//! declared [`Shape::IdeProperty`] — the shape whose documented meaning is "an
//! IDE property the host owns … can only be reported, because writing it means
//! guessing the host's serialisation" — which keeps every verb off the file
//! structurally, not by convention: the file is shared with every other
//! extension, it carries no credential of this client's, and VS Code keeps no
//! local backup set to restore from, so the generic `CONFIG-CORRUPT` advice
//! ("delete the file so the client starts on its own defaults") would be
//! destructive here. A malformed settings JSON is VS Code's own alarm first;
//! this adapter's report names it as the silent degrade it is — every `llm.*`
//! key reverting to its default, which routes the client to the HF Inference
//! API and `bigcode/starcoder` without a word (`llm-vscode/behaviours.md:31`).
//!
//! `self_heals` is empty for the same reason: the client documents no restore,
//! no quarantine and no backup walk. Its own "recovery" for a bad setting is
//! *the default*, which is a silent degradation, not a repair.
//!
//! ## Documented runtime blocks with no registry class today
//!
//! Enumerated whole, because the operator's instruction is that the named
//! examples are a floor and the client plainly can fail in more ways than the
//! registry has classes. Each is a report-only behaviour with its exact action
//! and destination; rule 33 makes that a complete behaviour, not a stub.
//!
//! 1. **`no encoding kind provided by the client`** — the LSP client never told
//!    the server its position encoding (`llm-vscode/status-codes.md:28,39`).
//!    *Action:* "Developer: Reload Window" so the language server
//!    re-initialises; retry. Self-clearing on reload.
//!
//! 2. **`unknown backend: {0}` / `unknown encoding kind: {0}`** — an
//!    unrecognised value arrived (`status-codes.md:39`). *Action:* set
//!    `llm.backend` to one of the documented four — `huggingface` (default),
//!    `ollama`, `openai`, `tgi`. *Destination:* the `settings` artifact.
//!
//! 3. **The TGI-shape error** — "You are attempting to parse a result in the
//!    API inference format when using the `tgi` backend": a `Generations` array
//!    where TGI returns one `Generation` (`status-codes.md:32`). *Action:* point
//!    `llm.backend`/`llm.url` at a compatible server. *Destination:* the
//!    `settings` artifact.
//!
//! 4. **`invalid repository id` / `invalid tokenizer path`** — a malformed
//!    `llm.tokenizer` (`status-codes.md:35`, `behaviours.md:31`). *Action:* fix
//!    the path, repo id or URL. *Destination:* the `settings` artifact.
//!
//! 5. **A tokenizer file gone or truncated at request time** — `io error: {0}`
//!    or `tokenizer error: {0}`. The `{path}` form is a local file,
//!    `{repository, api_token}` downloads from HF, `{url, to}` over HTTP
//!    (`behaviours.md:28`), so an interrupted download or a deleted file lands
//!    here. *Action:* restore the file, fix the setting, or leave
//!    `llm.tokenizer` null and let the client count characters. *Destination:*
//!    the `settings` artifact. This is the "an expected file is gone or
//!    truncated" case, and it is report-only: the file is the operator's.
//!
//! 6. **The internal failures** — `rope error`, `serde json error`,
//!    `tokenizer error`, `tree-sitter language error`, `tokio join error`, and
//!    `tree-sitter parse error: timeout possibly exceeded`
//!    (`status-codes.md:38,50`). *Action:* reduce `llm.contextWindow` (default
//!    2048) or retry. No repair exists and none is invented.
//!
//! 7. **`http error: {0}`** — a reqwest transport failure: the network, DNS or
//!    TLS (`status-codes.md:29`). *Action:* check the endpoint and the network.
//!    *Destination:* `llm.url`. `llm.tlsSkipVerifyInsecure` (default false) is a
//!    per-setting TLS bypass (`behaviours.md:42`) — a security-relevant switch
//!    the tool reports and never touches, exactly as it never blanks a
//!    credential store.
//!
//! 8. **`io error: {0}`** — a filesystem failure anywhere in the path, from the
//!    tokenizer file to the LSP binary (`status-codes.md:30`). *Action:* check
//!    paths and permissions.
//!
//! 9. **A streaming-only endpoint** — `build_body` inserts `"stream": false`
//!    for Ollama/OpenAI/LlamaCpp and "no SSE handling exists", so "a
//!    streaming-only endpoint will fail" (`behaviours.md:39`). *Action:* point
//!    `llm.url` at a server that answers non-streaming completions.
//!    *Destination:* the `settings` artifact.
//!
//! 10. **`llm.disableUrlPathCompletion` with a path-less URL** — by default
//!     `build_url` normalises a mis-set base URL ("a mis-set base URL is
//!     repaired, not rejected", `behaviours.md:26`), but with completion
//!     disabled a wrong `llm.url` fails at request time instead. *Action:* clear
//!     the flag or fix the URL. *Destination:* the `settings` artifact.
//!
//! 11. **The template/workspace precedence trap** — `llm.configTemplate` writes
//!     to Global scope and "a workspace setting on the same key still wins", so
//!     "a template choice can be silently overridden by a workspace setting"
//!     (`behaviours.md:22`). *Destination:* the workspace's
//!     `.vscode/settings.json`, which is project-relative and outside the home
//!     tree this sweep resolves — named here, never resolved, never written.
//!
//! 12. **The silent sizing traps** — a mis-set `llm.contextWindow` trims the
//!     prompt silently ("a wrong context window changes routing/quality
//!     silently", `behaviours.md:28`), `llm.tokensToClear` (default
//!     `["<|endoftext|>"]`) strips tokens from the output, and
//!     `format_generations` truncates single-line completions at the first
//!     newline — "visible completions are post-processed, not raw"
//!     (`behaviours.md:30`). *Action:* fix the setting. *Destination:* the
//!     `settings` artifact.
//!
//! 13. **No retry anywhere** — "No retry/backoff exists anywhere in the path: a
//!     failed request sets an error state and the call ends"
//!     (`behaviours.md:38`). One shot per keystroke-pause, which is why nothing
//!     in this record takes a wait-and-retry verb: the client documents no
//!     backoff to wait through.
//!
//! ## What the docs do not establish, and one README contradiction
//!
//! - The folder README records the repository as "UNVERIFIED (repo not found:
//!   hint/llm-vscode 404; no other location located)" while the other three
//!   files are written from the located repo `huggingface/llm-vscode` and say
//!   so (`status-codes.md:9-13`, `messages.md:9-15`, `behaviours.md:76`). The
//!   README was left untouched per instruction; this record follows the three
//!   sourced files, which is why `unresearched` is false and every row above
//!   cites one of them.
//! - The per-platform config path is UNVERIFIED in the README and appears in
//!   none of the other three files either — the tree is the *host's*, so it is
//!   resolved per platform in this module rather than cited.
//! - "Session/state handling beyond the LSP document map and the VS Code secret
//!   store is not documented" (`behaviours.md:83`), yet the host persists
//!   extension state in `globalStorage/state.vscdb`; the `state` artifact is
//!   named report-only on that basis and flagged here as host-asserted, not
//!   client-documented.
//! - No concurrency limits, no pagination or idempotency, and no MCP surface
//!   (`behaviours.md:80-86`). No numeric exit-code table for `llm-ls`
//!   (`status-codes.md:70-73`); 101 on panic and 0 on clean shutdown are Rust's
//!   own defaults — recorded, not guessed.
//! - The status table's own caution is load-bearing for this adapter: llm-ls
//!   maps **no** HTTP status (`status-codes.md:75`), so every provider-side
//!   classification here comes from *recorded evidence* or the dead-provider
//!   registry, never from a status the client reports — the client reports
//!   none.
//! - The extension fires one request per keystroke-pause with no cap
//!   (`behaviours.md:81`), so two rapid edits can race two completions into one
//!   document. The client documents no behaviour for the interleaving, and none
//!   is invented here.

use crate::recovery::adapters::{Adapter, Artifact, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// llm-vscode — the extension whose configuration is the host's, so the tool's
/// whole surface over it is detection, naming and the operator's own re-entry
/// path.
///
/// ## The classes this client exhibits, and who repairs them
///
/// | class | artifact | why it belongs here | verb |
/// | --- | --- | --- | --- |
/// | `CONFIG-CORRUPT` | `settings` | a settings JSON that will not parse makes VS Code fall back to defaults for *every* `llm.*` key — the client silently reroutes to the HF Inference API (`llm-vscode/behaviours.md:31`) | none: report. Rule 40 — the blob is the host's |
/// | `PARTIAL-WRITE` | `settings`, `token` | a truncated settings write, a leftover staging temp beside it, or a truncated `~/.cache/huggingface/token` from an interrupted `huggingface-cli` write | none: report. The debris is never swept and never consumed |
/// | `SESSION-DB-CORRUPT` | `state` | the host's `state.vscdb`: wrong header, failed integrity, or a lock the tool must never break | **none** — the class's only automatic licence is crush.db's compare-and-swap (`RECOVERY-REMAINING-CLASSES.md` §11). Rule 52 decides the rest: user-toggled |
/// | `CREDENTIAL-INVALID` | `token` | `~/.cache/huggingface/token` present but empty is the documented shape that ends in `invalid header value: {0}` relayed to the operator (`llm-vscode/status-codes.md:33`) | none: report. A credential is never written, copied or blanked |
/// | `PROVIDER-ENDPOINT-DEAD` | `settings` | `llm.url` names the endpoint; the dead-provider registry is a pure host→note map and never a live probe | none: report. A correct config is never rewritten because the endpoint behind it died |
/// | `PROVIDER-QUOTA-EXHAUSTED` | `settings` | llm-ls maps no status, so a provider's quota wall arrives as an opaque relayed body that *looks* like a client error; the tool is the only alarm that can call it the provider's | none: report. Never bench an account for a client's bug |
///
/// ## The hard blocks, each with its exact action and destination
///
/// 1. **The API token cannot be used.** Either the VS Code secret-storage entry
///    `apiToken` is empty, or `~/.cache/huggingface/token` exists but is empty
///    or truncated, or the stored token is not a valid header value — the relayed
///    text is `invalid header value: {0}` (`llm-vscode/status-codes.md:33`,
///    `llm-vscode/messages.md:44`). *Action:* run `Llm: Login` from the Command
///    Palette and paste a token from `https://hf.co/settings/token` — the
///    extension's own prompt reads "Please enter your API token (find yours at
///    hf.co/settings/token)"
///    (`llm-vscode/messages.md:23`); `Llm: Logout` first if a stale token is
///    stored ("Llm: Logged out" is the documented delete,
///    `llm-vscode/messages.md:25`). *Destination:* VS Code's secret storage —
///    **never** `settings.json`, because the token is documented to live only in
///    the secret store (`llm-vscode/behaviours.md:49`). The tool neither reads a
///    token into a report nor writes one.
///
/// 2. **The state database is corrupt or locked.** `state.vscdb` — the host's
///    global-storage SQLite — has a wrong 16-byte header, fails an integrity
///    check, or cannot be opened exclusively. The client documents **no**
///    recovery for it (`llm-vscode/behaviours.md:83`: "Session/state handling
///    beyond the LSP document map and the VS Code secret store is not
///    documented"). *Action:* none the tool may take — a session database is
///    irreversible state and stays user-toggled (rule 52). Any verb the
///    coordinator ever lands over this artifact must snapshot the **whole file**
///    first at its own mode into the tool's quarantine (0700 root, 0600 file),
///    re-read and re-validate after, and roll back from the snapshot when the
///    re-read does not verify — the crush.db `RowCompareAndSwap` shape is the
///    only licensed data-plane repair in the corpus and it is crush's, not this
///    client's. Deleting, rebuilding or row-editing a VS Code global store is a
///    state migration, not a repair, and it is not this tool's to perform.
///
/// 3. **The settings blob does not parse, or a `llm.*` key is the wrong type.**
///    *Action:* repair the JSON by hand at the resolved path, or set the key
///    through the Settings editor (Ctrl+, → User settings → the `llm.*`
///    extension). *Destination:* the user-settings JSON named by the `settings`
///    artifact. There is no client-owned backup set to restore from — VS Code
///    keeps none locally, and its Settings Sync copy lives on the host's own
///    cloud surface — and the tool never deletes the file: it is shared with
///    every other extension the operator has installed.
///
/// 4. **`llm.url` names an endpoint that is gone.** The dead-provider registry
///    condemns it offline, by host. *Action:* repoint `llm.url` (and, with it,
///    `llm.modelId` and `llm.backend`) or clear `llm.url` so the HF Inference
///    API default applies. *Destination:* the `settings` artifact. Closes with
///    the standing sentence: no configuration change was made and none would
///    help.
///
/// 5. **The account's quota or tier is the wall.** A 402, a spend-limit 429
///    (`x-should-retry: false`), or the documented free-tier throttle. *Action:*
///    log in, or subscribe. *Destination:* the two the client's own warning
///    names — `Llm: Login`, and `https://huggingface.co/pricing#pro`
///    (`llm-vscode/behaviours.md:53-54`). This is the provider's vocabulary and
///    is never phrased as a crash.
///
/// 6. **The LSP binary cannot start.** `llm.lsp.binaryPath` (bundled binary, or
///    an override the docs say gets its `~` expanded,
///    `llm-vscode/behaviours.md:43`) pointing at a file that does not exist, or
///    a bundled binary the extension update removed. The client is then dead —
///    no completions and no relayed error, only VS Code's own spawn failure.
///    *Action:* clear `llm.lsp.binaryPath` so the bundled binary is used, or
///    reinstall the extension. *Destination:* the `settings` artifact.
///    (No registry class covers a spawn failure today; named here, per the
///    module doc's enumeration.)
///
/// 7. **`llm-ls` panics binding its socket.** `--socket <PORT>` mode binds
///    `127.0.0.1:{port}`; the documented panics are `failed to bind tcp listener
///    to {addr}` and `failed to accept new connections on {addr}`
///    (`llm-vscode/status-codes.md:65-66`). *Action:* free the port or choose
///    another. *Destination:* `llm.lsp.port` in the `settings` artifact, with
///    `llm.lsp.port` set client-side to match. (A bind failure is not
///    `LOCK-HELD`: no client lock file exists, and this client documents none.)
///
/// 8. **`llm.url` is null on a backend that has no default.** "when null will
///    use the default url for the Inference API … it will error for other
///    backends as there is no sensible default URL"
///    (`llm-vscode/behaviours.md:25`, `:31`: "Missing config fails at request
///    time, not startup"). *Action:* set `llm.url`, or switch `llm.backend` back
///    to `huggingface`. *Destination:* the `settings` artifact.
///
/// ## Documented conditions that clear themselves
///
/// Named so the tool does not bench or alarm them: a backend reporting `is
/// currently loading` is a warning the client shows while the model warms up
/// (`llm-vscode/messages.md:26`, `llm-vscode/status-codes.md:47`) — wait, and
/// the next keystroke-pause after `llm.requestDelay` (default 150 ms) fires a
/// fresh request; the position-mapping errors (`range out of bounds`, `index
/// out of bounds`, `line out of bounds`, `slice out of bounds`) clear on a
/// re-synced buffer and a retry (`llm-vscode/status-codes.md:34`); a `Canceled`
/// request is silent by design (`llm-vscode/messages.md:28`,
/// `llm-vscode/status-codes.md:48`); and the per-hour unauthenticated warning
/// is rate-limited to once per `MAX_WARNING_REPEAT = 3600` seconds by the
/// client's own `unauthenticated_warn_at` (`llm-vscode/status-codes.md:55`), so
/// seeing it twice in an hour is not a new fault.
///
/// ## The provider-payload family, named whole
///
/// The operator's floor, not a ceiling: llm-ls spreads `llm.requestBody` into
/// the POST body verbatim and relays whatever the server answers as
/// `openai error: {0}` — rendered `{loc}: {msg} ({type})` per entry from a
/// `{"detail":[…]}` body — or as `inference api error: {0}` /
/// `llama.cpp error: {0}` / `ollama error: {0}` / `tgi error: {0}` from an
/// `{"error": …}` body (`llm-vscode/behaviours.md:40`,
/// `llm-vscode/status-codes.md:31,36-37`). Every one of these therefore arrives
/// at this client as a *relayed upstream body*, and none of them is a client
/// crash: too many images, an image over the size cap, a prompt too long, a
/// context overflow, an unsupported parameter for the model, a model not
/// enabled on the account, a content-moderation refusal, malformed base64 in a
/// media-carrying request. The handler is the same for all of them: report the
/// relayed detail **verbatim**, name the client-side levers the docs give —
/// `llm.contextWindow` (default 2048, the prompt trim), `llm.tokenizer`,
/// `llm.requestBody` (the arbitrary parameters that ride along), `llm.modelId` —
/// and say plainly that the remaining causes are the provider's own limits and
/// belong to `rust/docs/providers/<FAMILY>/status-codes.md`. No account is
/// benched, no wait is prescribed for a hard rejection, and no config is
/// rewritten to "fix" a provider's answer.
pub fn llm_vscode(home: &str) -> Adapter {
    Adapter {
        slug: "llm-vscode",
        display: "llm-vscode",
        artifacts: vec![
            Artifact {
                // The whole configuration surface: every `llm.*` property VS
                // Code stores for this extension, in the host's own settings
                // JSON. `Shape::IdeProperty` is the declared ceiling — the host
                // owns the serialisation, the file is shared with every other
                // extension, and no `llm.*` entry is one the daemon manages
                // (this client has no MCP surface), so rule 40's "only entries
                // we manage" writes nothing here, ever. The detectors that do
                // not need a parse still read it: a truncated tail is
                // `PARTIAL-WRITE`, a leftover staging temp beside it is debris,
                // and a `llm.url` host in the dead-provider registry is
                // `PROVIDER-ENDPOINT-DEAD` — the last one needs the
                // namespaced key listed in `provider_url_keys`, requested from
                // the coordinator, because the generic URL-key walk
                // (`apiHost`/`base_url`/`baseUrl`/`url`/`uri`) never matches a
                // dotted VS Code setting name.
                id: "settings",
                path: llm_vscode_settings_path_here(home),
                shape: Shape::IdeProperty,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // VS Code's global-storage SQLite: the extension's persisted
                // state, beside every other extension's, under the host's
                // `Code/User/globalStorage` tree. Wrong header, failed
                // integrity, or a lock are `SESSION-DB-CORRUPT` findings, and
                // every one of them is user-toggled (rule 52): the class's only
                // automatic licence is crush.db's compare-and-swap and it does
                // not extend here, the store is never rebuilt, and the tool
                // never opens it for write — a live VS Code holds it while it
                // runs, which is the healthy case and not a finding. No
                // `retention_days` and no `db_error_code`: the client documents
                // neither a window nor a data-inconsistency code
                // (`llm-vscode/behaviours.md:83`).
                id: "state",
                path: llm_vscode_state_path_here(home),
                shape: Shape::Sqlite,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // The documented on-disk token source: `Llm: Login` reads
                // `~/.cache/huggingface/token` first ("Llm: Logged in from
                // cache: ~/.cache/huggingface/token …") and otherwise prompts
                // (`llm-vscode/behaviours.md:50`, `llm-vscode/messages.md:22`).
                // An absent file is the healthy logged-out state; a present but
                // empty one is the documented shape that ends as
                // `invalid header value: {0}` relayed to the operator
                // (`llm-vscode/status-codes.md:33`). Presence and emptiness are
                // all the tool checks: a token's bytes are never read into a
                // report, a log line or a snapshot detail, and never written.
                // The VS Code secret-storage entry itself (`ctx.secrets`, key
                // `apiToken`, `llm-vscode/behaviours.md:49`) is host-bound —
                // macOS Keychain / Windows Credential Manager / Linux Secret
                // Service — and `omega-agent-studio` has no cross-platform keychain
                // presence probe today (`RECOVERY-REMAINING-CLASSES.md` §9), so
                // it is named in the module doc's re-entry path rather than
                // declared here as a `KeychainEntry` whose borrowed path would
                // read the wrong bytes.
                id: "token",
                path: llm_vscode_token_path(home),
                shape: Shape::SecretStore,
                gate_installed: true,
                credential_keys: &["apiToken"],
                ..Artifact::bare()
            },
        ],
        // No licence: the client documents no restore, quarantine or backup
        // walk of its own, so nothing here is automatic. `self_heals` staying
        // empty is what keeps `CONFIG-CORRUPT`'s registry-wide automatic verb
        // and `SESSION-DB-CORRUPT`'s compare-and-swap off this client's
        // artifacts — the shape ceiling keeps the verb off the settings file,
        // and the buckets keep it off the database.
        self_heals: vec![],
        degrades_silently: vec![
            // A settings blob that will not parse makes every `llm.*` key
            // revert to its default: the client silently reroutes to the HF
            // Inference API and `bigcode/starcoder` with no message of its own
            // (`llm-vscode/behaviours.md:24,31`).
            FailureClass::ConfigCorrupt,
            // A truncated settings write, or a leftover staging temp beside it,
            // or a truncated `~/.cache/huggingface/token` from an interrupted
            // `huggingface-cli` write. The debris is reported and never swept:
            // a temp the host may still be writing is never deleted, and the
            // only copy of a truncated token is never consumed.
            FailureClass::PartialWrite,
            // `state.vscdb` corrupt or locked. The host does not alarm on its
            // own global store, so the tool is the only alarm — and the answer
            // is a report, never a rebuild (rule 52).
            FailureClass::SessionDbCorrupt,
            // The token cannot be used. The client relays
            // `invalid header value: {0}` verbatim, and an unauthenticated run
            // degrades to the rate-limited free tier with only a once-per-hour
            // advisory (`llm-vscode/behaviours.md:53`).
            FailureClass::CredentialInvalid,
            // The provider's vocabulary, surfaced because llm-ls maps no HTTP
            // status (`llm-vscode/status-codes.md:75`): a quota wall, a spend
            // limit or a plan gate arrives as an opaque relayed body that looks
            // like a client error, and the tool is the only alarm that can call
            // it the provider's. The destination is the client's own warning
            // text: `Llm: Login`, or `https://huggingface.co/pricing#pro`.
            // Never a crash, never a bench.
            FailureClass::ProviderQuotaExhausted,
            // `llm.url` names an endpoint that is gone. Decided offline from
            // the dead-provider registry — a pure host map, never a live probe
            // — and reported, never repaired: a correct config is not rewritten
            // because the endpoint behind it died.
            FailureClass::ProviderEndpointDead,
        ],
        // Nothing documented kills the process. The closest candidates are
        // `llm-ls`'s two documented socket panics
        // (`llm-vscode/status-codes.md:65-66`) and an unspawnable LSP binary
        // (`llm.lsp.binaryPath`, `llm-vscode/behaviours.md:43`), and both stop
        // the *backend* while VS Code — and the operator's session — keeps
        // running; neither maps to a registry class today. They are named in
        // the module doc's hard blocks with their exact destination, which is
        // the honest treatment until a class exists. An empty `fatal` is a
        // documentation fact here, not optimism.
        fatal: vec![],
        unresearched: false,
    }
}

/// The `Code/User` directory this client's settings and its state live under,
/// per platform.
///
/// The host resolves the whole editor tree relative to the user's home: Linux
/// `~/.config/Code/User`, macOS
/// `~/Library/Application Support/Code/User`, Windows
/// `%APPDATA%\Code\User` — `%APPDATA%` is `%USERPROFILE%\AppData\Roaming`, which
/// is why the Windows arm joins `AppData/Roaming` onto the same home rather
/// than reading the variable. The caller hands in the platform's
/// already-resolved `home` and the macOS flag, so every variant is provable on
/// whichever host compiles it (rule 54 — an absolute path from any one machine
/// is never written down). An empty home resolves to nothing: a target with no
/// home is not a target, never a relative path in the working directory.
///
/// This names the **stable** `Code` tree. The Insiders build
/// (`Code - Insiders`), VSCodium (`VSCodium`) and a `--user-data-dir` /
/// portable-mode launch each keep their own tree with the same shape, and none
/// of them is documented in this client's corpus; a client installed under one
/// of them is invisible to this sweep, which is named in the module doc rather
/// than guessed at with a second set of paths.
fn llm_vscode_user_dir(home: &str, macos: bool) -> String {
    let relative = if cfg!(windows) {
        "AppData/Roaming/Code/User"
    } else if macos {
        "Library/Application Support/Code/User"
    } else {
        ".config/Code/User"
    };
    home_path(home, relative)
}

/// The user-settings JSON that carries every `llm.*` property — the whole
/// configuration surface of this client (`llm-vscode/behaviours.md:21`).
pub fn llm_vscode_settings_path(home: &str, macos: bool) -> String {
    home_path(&llm_vscode_user_dir(home, macos), "settings.json")
}

/// The settings path on the host this binary was built for, which is what a
/// real repair runs against. A test drives the parameter form so every variant
/// is provable on whichever host compiles it.
pub fn llm_vscode_settings_path_here(home: &str) -> String {
    llm_vscode_settings_path(home, cfg!(target_os = "macos"))
}

/// VS Code's global-storage SQLite — the extension's persisted state, in the
/// same `Code/User` tree the settings live in.
///
/// The host documents one global store per user-data directory
/// (`globalStorage/state.vscdb`), shared by every extension that keys global
/// state; this client's docs say only that state handling "beyond the LSP
/// document map and the VS Code secret store is not documented"
/// (`llm-vscode/behaviours.md:83`), so this path is asserted from the host's
/// behaviour and the artifact is report-only — never written, never rebuilt.
pub fn llm_vscode_state_path(home: &str, macos: bool) -> String {
    home_path(
        &llm_vscode_user_dir(home, macos),
        "globalStorage/state.vscdb",
    )
}

/// The state path on the host this binary was built for.
pub fn llm_vscode_state_path_here(home: &str) -> String {
    llm_vscode_state_path(home, cfg!(target_os = "macos"))
}

/// The documented on-disk token source: `Llm: Login` reads
/// `~/.cache/huggingface/token` first and falls back to its prompt
/// (`llm-vscode/behaviours.md:50`, `llm-vscode/messages.md:22`).
///
/// One relative path serves all three platforms, because `huggingface-cli`
/// writes `~/.cache/huggingface/token` wherever the operator's home is. The
/// client's docs name no environment variable that relocates it, so no
/// `PATH-RELOCATED` row is declared for it: a variable the corpus does not
/// document is not invented into this record.
pub fn llm_vscode_token_path(home: &str) -> String {
    home_path(home, ".cache/huggingface/token")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recovery::adapters::shape_is_parseable;
    use crate::recovery::classify::{Probe, classify_with};

    /// A home that names nobody: the tests must not carry an absolute path from
    /// any developer's machine (rule 26), and a synthetic home keeps every
    /// assertion about *shape* rather than about one host.
    const HOME: &str = "/home/example-user";

    /// The artifact this adapter names, by id.
    fn artifact<'a>(adapter: &'a Adapter, id: &str) -> &'a Artifact {
        adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == id)
            .expect(id)
    }

    /// The three documented surfaces are named, and the client is not an
    /// unresearched stub: the three sourced files publish its behaviour. The
    /// revert that breaks this test: deleting an artifact, so a documented
    /// failure surface silently stops being surveyed.
    #[test]
    fn the_adapter_names_the_documented_surfaces() {
        let adapter = llm_vscode(HOME);
        assert_eq!(adapter.slug, "llm-vscode");
        assert_eq!(adapter.display, "llm-vscode");
        assert!(
            !adapter.unresearched,
            "the docs publish the config surface, so this is not a stub"
        );
        let ids: Vec<&str> = adapter.artifacts.iter().map(|a| a.id).collect();
        for expected in ["settings", "state", "token"] {
            assert!(
                ids.contains(&expected),
                "{expected} is a documented surface"
            );
        }
    }

    /// Every artifact resolves per platform from the caller's home, never as an
    /// absolute path from any one machine (rule 54), and on the host's own
    /// separator.
    #[test]
    fn every_artifact_resolves_per_platform_from_the_given_home() {
        let separator = std::path::MAIN_SEPARATOR;
        let linux = format!(
            "{HOME}{separator}.config{separator}Code{separator}User{separator}settings.json"
        );
        let macos = format!(
            "{HOME}{separator}Library{separator}Application Support{separator}Code{separator}User{separator}settings.json"
        );
        assert_eq!(llm_vscode_settings_path(HOME, false), linux);
        assert_eq!(llm_vscode_settings_path(HOME, true), macos);
        let here = if cfg!(target_os = "macos") {
            macos
        } else {
            linux
        };
        assert_eq!(llm_vscode_settings_path_here(HOME), here);
        assert_eq!(
            llm_vscode_state_path(HOME, false),
            format!(
                "{HOME}{separator}.config{separator}Code{separator}User{separator}globalStorage{separator}state.vscdb"
            )
        );
        assert_eq!(
            llm_vscode_token_path(HOME),
            format!("{HOME}{separator}.cache{separator}huggingface{separator}token"),
            "huggingface-cli writes one cache path on all three platforms"
        );
        // The state store sits beside the settings, in the same host tree.
        let settings = llm_vscode_settings_path(HOME, false);
        let state = llm_vscode_state_path(HOME, false);
        let user_dir = std::path::Path::new(&settings)
            .parent()
            .expect("parent")
            .to_string_lossy()
            .into_owned();
        assert!(
            state.starts_with(&user_dir),
            "the state store is under Code/User"
        );
    }

    /// An unconfigured home must not resolve to a relative path in the working
    /// directory: a target with no home is not a target.
    #[test]
    fn an_empty_home_is_no_target_not_a_relative_path() {
        let adapter = llm_vscode("");
        assert!(
            adapter.artifacts.iter().all(|a| a.path.is_empty()),
            "no home resolves to nothing, not to ./Code/User/settings.json"
        );
        assert!(llm_vscode_settings_path("", true).is_empty());
        assert!(llm_vscode_state_path("", false).is_empty());
        assert!(llm_vscode_token_path("").is_empty());
    }

    /// The settings artifact is the host's, so the verb ceiling is report-only
    /// by shape — the structural reason the tool never rewrites the operator's
    /// whole editor settings (rule 40: no `llm.*` entry is one the daemon
    /// manages, because this client has no MCP surface). The revert that breaks
    /// this test: an agent declares the file `Shape::Json` and a sweep's
    /// restore advice becomes "delete the file so the client starts on its own
    /// defaults" over a blob every other extension shares.
    #[test]
    fn the_settings_artifact_is_the_hosts_and_never_written() {
        let adapter = llm_vscode(HOME);
        let settings = artifact(&adapter, "settings");
        assert_eq!(
            settings.shape,
            Shape::IdeProperty,
            "the host owns the serialisation; the tool reports and never writes"
        );
        assert!(
            !shape_is_parseable(settings.shape),
            "a repair never writes what it has not proven it can parse"
        );
        assert!(
            settings.backups.is_none(),
            "VS Code keeps no local backup set, so there is nothing of the client's own to restore from"
        );
        assert!(
            !settings.resets_to_empty,
            "the client never resets a shared host file to empty"
        );
        assert!(
            settings.mcp_entry_key.is_none(),
            "no MCP surface exists, so no registration is managed here"
        );
    }

    /// A truncated settings write is `PARTIAL-WRITE` — reported, never swept —
    /// and a whole one is not a finding at all. The revert that breaks this
    /// test: dropping the debris/truncation read over the host file, so an
    /// interrupted VS Code settings write goes unnoticed.
    #[test]
    fn a_truncated_settings_write_is_reported_and_never_repaired() {
        let dir = tempfile::tempdir().expect("temp dir");
        let home = dir.path().to_string_lossy().into_owned();
        let adapter = llm_vscode(&home);
        let settings = artifact(&adapter, "settings").clone();
        std::fs::create_dir_all(
            std::path::Path::new(&settings.path)
                .parent()
                .expect("parent"),
        )
        .expect("dir");
        std::fs::write(
            &settings.path,
            br#"{"llm.url": "https://api.example.com/v1"#,
        )
        .expect("write truncated");
        assert_eq!(
            classify_with(&settings, &home, &Probe::bare()),
            Some(FailureClass::PartialWrite),
            "the file stops mid-structure: the partial-write case"
        );
        assert!(
            !adapter.self_heals.contains(&FailureClass::PartialWrite),
            "no licence: the debris of a host write is reported, never swept"
        );
        std::fs::write(
            &settings.path,
            br#"{"llm.url": "https://api.example.com/v1", "llm.modelId": "m"}"#,
        )
        .expect("write whole");
        assert_eq!(
            classify_with(&settings, &home, &Probe::bare()),
            None,
            "a whole settings file is the healthy case"
        );
    }

    /// The state database: wrong header is `SESSION-DB-CORRUPT`; a real header
    /// with no store opened is not. The class's registry-wide verb is crush's
    /// compare-and-swap licence and this client does **not** inherit it — rule
    /// 52 keeps an irreversible session store user-toggled. The revert that
    /// breaks this test: adding `SessionDbCorrupt` to `self_heals`, which would
    /// let a sweep rewrite the host's global state behind every extension's
    /// back.
    #[test]
    fn the_state_database_is_reported_and_never_repaired() {
        let dir = tempfile::tempdir().expect("temp dir");
        let home = dir.path().to_string_lossy().into_owned();
        let adapter = llm_vscode(&home);
        let state = artifact(&adapter, "state").clone();
        assert_eq!(
            state.shape,
            Shape::Sqlite,
            "the host's global store is a SQLite database"
        );
        std::fs::create_dir_all(std::path::Path::new(&state.path).parent().expect("parent"))
            .expect("dir");
        std::fs::write(&state.path, b"not a database at all").expect("write garbage");
        assert_eq!(
            classify_with(&state, &home, &Probe::bare()),
            Some(FailureClass::SessionDbCorrupt),
            "a wrong sixteen-byte header is not a store"
        );
        assert!(
            !adapter.self_heals.contains(&FailureClass::SessionDbCorrupt),
            "the only automatic licence is crush.db's; a VS Code global store stays user-toggled"
        );
        assert!(
            adapter
                .degrades_silently
                .contains(&FailureClass::SessionDbCorrupt),
            "the host alarms nothing here, so the tool is the alarm"
        );
        assert!(
            state.db_error_code.is_none(),
            "the client documents no data-inconsistency code"
        );
        std::fs::write(&state.path, b"SQLite format 3\0 padding to sixteen bytes")
            .expect("write header");
        assert_eq!(
            classify_with(&state, &home, &Probe::bare()),
            None,
            "a real header with no opened store is not a finding"
        );
    }

    /// The token store: an absent cache file is the healthy logged-out state; a
    /// present-but-empty one is the documented shape that ends as
    /// `invalid header value: {0}`; a real token is not flagged and its bytes
    /// are never read into a report. The revert that breaks this test: a
    /// "repair" that writes, copies or blanks a credential.
    #[test]
    fn the_token_store_is_presence_checked_and_never_written() {
        let dir = tempfile::tempdir().expect("temp dir");
        let home = dir.path().to_string_lossy().into_owned();
        let adapter = llm_vscode(&home);
        let token = artifact(&adapter, "token").clone();
        std::fs::create_dir_all(std::path::Path::new(&token.path).parent().expect("parent"))
            .expect("dir");
        assert_eq!(
            classify_with(&token, &home, &Probe::bare()),
            None,
            "no cache file is being logged out, not a broken credential"
        );
        std::fs::write(&token.path, b"").expect("write empty");
        assert_eq!(
            classify_with(&token, &home, &Probe::bare()),
            Some(FailureClass::CredentialInvalid),
            "present but empty is the documented shape that ends in invalid header value"
        );
        assert!(
            !adapter
                .self_heals
                .contains(&FailureClass::CredentialInvalid),
            "a credential is never written, copied or blanked"
        );
        std::fs::write(&token.path, b"hf_aTokenThatIsNeverRead").expect("write token");
        assert_eq!(
            classify_with(&token, &home, &Probe::bare()),
            None,
            "a real token is not flagged, and its bytes stay out of every report"
        );
        assert_eq!(token.credential_keys, ["apiToken"]);
    }

    /// No class the client does not exhibit is declared: no env surface, no
    /// relocation variable, no trust store, no lock, no schema facts, no
    /// retention window. The revert that breaks this test: an agent borrows a
    /// field from another client's adapter and the tool starts flagging
    /// conditions this client documents nothing about.
    #[test]
    fn no_class_is_declared_that_the_client_does_not_exhibit() {
        let adapter = llm_vscode(HOME);
        for named in &adapter.artifacts {
            assert!(named.env_rows.is_empty(), "no env-only surface exists");
            assert!(
                named.relocation_vars.is_empty(),
                "no relocation variable is documented for this client"
            );
            assert!(named.trust_classes.is_empty(), "no trust surface exists");
            assert!(named.trust_fingerprint_key.is_none());
            assert!(named.lock_name.is_none(), "no client lock is documented");
            assert!(
                named.schema.is_none(),
                "no version marker or migration exists"
            );
            assert!(
                named.retention_days.is_none(),
                "no retention window is documented"
            );
            assert!(
                !named.irreversible,
                "no one-way revert store is documented for this client"
            );
        }
    }

    /// The two vocabularies, encoded so a future edit cannot mix them. The
    /// provider classes are declared because llm-ls relays an opaque body for
    /// every upstream failure and the tool is the only alarm that can say which
    /// side failed — and none of them is `self_heals`, so no sweep ever acts on
    /// one without the operator. The revert that breaks this test: moving a
    /// provider class into `self_heals`, or reporting a quota wall as a crash.
    #[test]
    fn the_provider_vocabulary_is_never_a_client_crash() {
        let adapter = llm_vscode(HOME);
        assert!(
            adapter.self_heals.is_empty(),
            "the client documents no recovery of its own, so nothing is automatic"
        );
        assert!(
            adapter.fatal.is_empty(),
            "nothing documented kills the process; the socket panics are named in the module doc"
        );
        for class in [
            FailureClass::ProviderQuotaExhausted,
            FailureClass::ProviderEndpointDead,
        ] {
            assert!(
                adapter.degrades_silently.contains(&class),
                "{class} is the provider's vocabulary, surfaced with its own destination"
            );
        }
        for class in [
            FailureClass::ConfigCorrupt,
            FailureClass::PartialWrite,
            FailureClass::SessionDbCorrupt,
            FailureClass::CredentialInvalid,
        ] {
            assert!(
                adapter.degrades_silently.contains(&class),
                "{class} is this client's own software failure, reported and never repaired"
            );
            assert!(
                !adapter.self_heals.contains(&class),
                "{class} carries no licence here: rule 40 and rule 52"
            );
        }
    }

    /// The classes this client does *not* exhibit are absent, so a detector
    /// never flags a VS Code extension for an MCP registration, a trust marker
    /// or a relocated home.
    #[test]
    fn the_absent_classes_are_absent() {
        let adapter = llm_vscode(HOME);
        for class in [
            FailureClass::PluginMcpBroken,
            FailureClass::TrustApprovalLoss,
            FailureClass::PathRelocated,
            FailureClass::EnvConfigInvalid,
            FailureClass::StaleBackup,
            FailureClass::StateLoss,
            FailureClass::SchemaDrift,
            FailureClass::LockHeld,
        ] {
            let declared = adapter.self_heals.contains(&class)
                || adapter.degrades_silently.contains(&class)
                || adapter.fatal.contains(&class);
            assert!(!declared, "{class} is not a surface this client documents");
        }
    }
}
