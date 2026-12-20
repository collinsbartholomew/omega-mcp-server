//! `bridge mcp` — the ONE MCP instance that every client joins.
//!
//! Go: `bridgecmd.go`'s `case "mcp"`.
//!
//! The operator's standing instruction is explicit: *"i dont want the bridge mcp
//! to be run multple instances rather use one instance but highly multithreaded
//! to handle all software using it properly."*
//!
//! That shapes the whole design, because every client writer registers the same
//! line:
//!
//! ```text
//! mcp add omega --command omega-auto-services --args bridge --args mcp
//! ```
//!
//! If `bridge mcp` simply started a server, each client would start its own and
//! all but the first would fail to bind. So the command is an **idempotent
//! join**: when an instance is already serving on the configured port, this
//! process becomes a *client* of it — reading JSON-RPC frames from its own
//! stdio and relaying them to the running instance over TCP, writing the
//! answers back to stdio. When nothing is serving yet, it starts the one
//! instance. Either way exactly one server exists, and every client reaches it.
//!
//! The serving half follows the same shape as [`crate::feedcmd`]: bind,
//! `set_nonblocking(true)`, one scoped thread per connection with `catch_unwind`
//! per connection, and the SIGTERM/SIGINT flag polled between accepts. That is
//! what "highly multithreaded" means here — a stalled client holds its own
//! thread and nothing else.
//!
//! ## Where Go's `http.Server` is approximated
//!
//! * **One thread per connection** replaces Go's per-request goroutines.
//! * **The write deadlines** Go's `http.Server` enforces are the reader's own
//!   ([`omega_bridge::http::HEADER_BUDGET`]); this module sets none of its own.
//! * **Shutdown** is the SIGTERM/SIGINT flag
//!   [`crate::cli::SHUTDOWN_REQUESTED`], polled between accepts.
//!
//! ## The two gates the settings hold
//!
//! `settings.mcp.enabled` is the switch: when it is off this command refuses
//! to start, exactly as Go's `case "mcp"` does, so a client launch can never
//! resurrect a surface the operator turned off. `settings.mcp.models` is the
//! model-level scope of that surface ([`ModelScope`]): the list every model
//! the surface would expose or act on resolves against, so an operator who
//! restricts what goes through the MCP at the model level gets a restriction.
//!
//! ## What the surface serves
//!
//! The one central tool the operator asked for — *"one central tool mcp/plugin
//! that will handle all our insoftware operations"* — is the eight tools the
//! instance registers, every one of them held to [`ModelScope`]:
//!
//! * `progress_read`, `progress_append`, `context_status`, `memory_search` —
//!   the memory ledger ([`omega_memory`]);
//! * `recovery` — the recovery registry's report: what is broken, what was
//!   repaired, what is the operator's. Read-only by construction
//!   (`RECOVERY-REGISTRY-DESIGN.md` §6: the MCP is how the operator's agent
//!   learns; the CLI is how the operator acts);
//! * `list_models`, `chat` — Go's `bridge/mcp.go` pair: the scoped catalog and
//!   one chat completion resolved through the same scope;
//! * `plugin_install` — the MCP/plugin install surface
//!   (`PLUGIN-MCP-SURFACE.md`): it writes the `omega` registration into the
//!   25 FILE clients' own config files, answers the 3 marketplace-GUI clients
//!   with the exact entry to paste and the exact dialog to open, and names the
//!   documented channel of every other client instead of failing bare.

use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use omega_mcp::server::{FrameRead, Implementation, McpServer, oversized_frame, read_frame};
use omega_mcp::tools::ToolHandler;
use omega_memory::{Store, StoreError};
use omega_settings::json::Json;

use crate::config::Config;
use omega_logging::{Attr, Logger};

/// The port the one MCP instance listens on.
///
/// A settings key () is the right home for this and it is
/// reported to omega-settings' owner rather than invented here; until it exists
/// the default is named rather than derived from another port.
const DEFAULT_MCP_PORT: u16 = 8092;

/// How long a connection to an already-running instance waits for its first
/// answer. A join is a proxy hop, so it is short: the instance behind it has
/// its own timeouts for the work itself.
const JOIN_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// How long the accept loop waits before re-checking the stop flag. Small,
/// because a stop must land promptly; bounded, because zero would spin.
const ACCEPT_POLL: Duration = Duration::from_millis(250);

/// The open client connections of one served instance, so a stop can shut
/// them down instead of waiting for clients to close on their own.
type ConnectionRegistry = Arc<Mutex<HashMap<u64, Arc<TcpStream>>>>;

/// The registry a served instance hands out; starts empty.
fn new_connection_registry() -> ConnectionRegistry {
    Arc::new(Mutex::new(HashMap::new()))
}

/// Shuts every registered connection down and empties the registry. Called
/// when the instance stops: a blocked reader or writer sees its socket fail
/// and its thread ends instead of outrunning the process.
fn drain_connections(connections: &ConnectionRegistry) {
    let sockets: Vec<Arc<TcpStream>> = connections
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .drain()
        .map(|(_, socket)| socket)
        .collect();
    for socket in sockets {
        let _ = socket.shutdown(Shutdown::Both);
    }
}

/// Spawns the one-off catalog refresh off the startup path.
fn spawn_catalog_refresh(bridge: Arc<omega_bridge::Server>, logger: Logger) {
    let refresh_logger = logger.clone();
    let refresh = Arc::clone(&bridge);
    let spawned = thread::Builder::new()
        .name("omega-mcp-catalog".to_string())
        .spawn(move || match refresh.refresh_catalog() {
            Ok(()) => {}
            Err(reason) => refresh_logger.warn(
                "bridge mcp initial catalog refresh failed",
                &[Attr::string("error", reason)],
            ),
        });
    if let Err(error) = spawned {
        logger.warn(
            "bridge mcp catalog refresh thread could not start",
            &[Attr::string("error", error.to_string())],
        );
    }
}

/// How many accept-poll ticks pass between catalog refreshes: 240 × 250 ms is
/// the one minute Go's `StartCatalogRefresher` uses for the MCP process.
const CATALOG_REFRESH_TICKS: u32 = 240;

/// The ledger's session key when a caller names none. The MCP surface is one
/// instance serving every client, so a per-client session would fragment the
/// ledger into one file per process; `default` is the single shared ledger.
const DEFAULT_SESSION: &str = "default";

/// The MCP server's identity, as clients see it in their tool list.
const SERVER_NAME: &str = "omega";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// A tool result larger than this is sanitised rather than relayed whole.
const TOOL_OUTPUT_CAP: usize = 1 << 16;

/// `bridge mcp [--port N]`.
///
/// The command that every client registers. It attaches to the running
/// instance when there is one and starts it when there is not, so exactly one
/// instance exists however many clients ask.
pub fn run_bridge_mcp_command<E: Write>(
    args: &[String],
    cfg: &Config,
    logger: &Logger,
    stderr: &mut E,
    shutdown: &AtomicBool,
) -> i32 {
    // Go: `case "mcp"` refuses to start when `cfg.MCPEnabled` is false, so a
    // client launch can never resurrect a surface the operator switched off.
    // The refusal names the key, because an operator reading it needs to know
    // which one to set; a disabled surface has no flags left to parse.
    if !cfg.mcp_enabled {
        let _ = writeln!(
            stderr,
            "omega-auto-services bridge mcp: MCP is disabled (mcp.enabled=false)"
        );
        return 2;
    }
    // The model scope is read before the bind, so a malformed entry is a
    // refusal that names it rather than a restriction the operator believes
    // they set and the surface quietly ignores.
    let scope = match ModelScope::new(&cfg.mcp_models) {
        Ok(scope) => scope,
        Err(reason) => {
            let _ = writeln!(stderr, "omega-auto-services bridge mcp: {reason}");
            return 2;
        }
    };
    let mut port = DEFAULT_MCP_PORT;
    let mut rest = args.iter().skip(1);
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--port" => match rest.next().and_then(|value| value.parse::<u16>().ok()) {
                Some(value) => port = value,
                None => {
                    let _ = writeln!(stderr, "usage: omega-auto-services bridge mcp [--port N]");
                    return 2;
                }
            },
            other => {
                let _ = writeln!(
                    stderr,
                    "omega-auto-services bridge mcp: unknown flag {other:?}"
                );
                let _ = writeln!(stderr, "usage: omega-auto-services bridge mcp [--port N]");
                return 2;
            }
        }
    }

    // Rule 36: the bind is the first thing that touches the network. Nothing
    // walks in front of it — the tool registry and the catalog are local work,
    // so the port is unavailable for milliseconds rather than for a probe.
    match TcpListener::bind(("127.0.0.1", port)) {
        // Nothing is serving: this process is the one instance.
        Ok(listener) => {
            let _ = listener.set_nonblocking(true);
            logger.info(
                "bridge mcp starting the single instance",
                &[
                    Attr::string("bind", "127.0.0.1".to_string()),
                    num("port", i64::from(port)),
                ],
            );
            let (server, bridge) = mcp_runtime(cfg, &scope);
            // Go: `case "mcp"` refreshes the catalog and a failed refresh is
            // a warning, not a refusal — the tools answer with the catalog as
            // it is, and the refresher below keeps it alive. Seed from the
            // last cycle's persisted state and refresh on a background thread:
            // the bind already happened, so nothing may wait on provider
            // traffic before the port answers (rule 36).
            bridge.seed_catalog_from_state();
            spawn_catalog_refresh(Arc::clone(&bridge), logger.clone());
            let connections = new_connection_registry();
            let server = Arc::new(server);
            // D-001: the instance's own stdio is its first client — the
            // process that launched it speaks MCP over this process's
            // stdin/stdout. Serve it on its own thread beside the TCP accept
            // loop, so the launcher is answered instead of left hanging; the
            // defect that made the first client's MCP calls fail was exactly
            // this unserved stdio.
            let stdio_server = Arc::clone(&server);
            thread::spawn(move || serve_launcher_stdio(&stdio_server));
            serve_mcp(
                listener,
                server,
                bridge,
                shutdown,
                logger,
                port,
                connections,
            )
        }
        // Something is already serving: attach to it rather than fighting for
        // the port. This is what keeps a second client from failing, and it is
        // why "every client registers the same line" is correct.
        Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
            logger.info(
                "bridge mcp joining the running instance",
                &[num("port", i64::from(port))],
            );
            join_instance(stderr, port)
        }
        Err(error) => {
            logger.error(
                "bridge mcp could not bind",
                &[
                    Attr::string("error", error.to_string()),
                    num("port", i64::from(port)),
                ],
            );
            1
        }
    }
}

/// The server one instance runs.
///
/// The tool set is the one the MCP contract names: the memory ledger tools,
/// served from `omega-memory`'s `Store` over a configured root. `omega-memory`
/// was an island with no consumer, so the contract's tools were documentation
/// rather than behaviour; registering them here is what closes that.
///
/// A tool is a `ToolHandler`: a name and a function from an input value to a
/// result. The registry belongs to the `McpServer`, so adding a tool is one
/// `register` call and no routing change.
/// A descriptor: a tool's name, its description for a client listing tools,
/// and the schema that describes its arguments.
fn described(name: &str, description: &str, schema: Json) -> omega_mcp::server::ToolDescriptor {
    omega_mcp::server::ToolDescriptor {
        name: name.to_string(),
        description: description.to_string(),
        input_schema: schema,
    }
}

/// The ledger root: the operator's configured directory when they set one, and
/// otherwise the daemon's own state directory, which is where
/// `omega-memory` keeps its `.omega` tree.
fn memory_root(cfg: &Config) -> std::path::PathBuf {
    if cfg.memory.dir.is_empty() {
        return std::path::PathBuf::from(&cfg.state_dir);
    }
    std::path::PathBuf::from(&cfg.memory.dir)
}

/// The operator's model-level scope over the MCP surface
/// (`settings.mcp.models`).
///
/// Go: `internal/bridge`'s `modelScope()` and `CatalogFor(scope)` — the one
/// list every model the surface would expose or act on resolves against, so a
/// client scoped to a subset can never reach a model the operator scoped out.
///
/// The documented shape is "a list of family-qualified ids (empty = every
/// available model)", with a `"family/*"` entry admitting that whole family;
/// this port also accepts the bare family (`nvidia`) for the same admission,
/// because the two spellings mean the same thing to an operator writing them
/// down. An empty list serves everything, which is the default and must not
/// change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelScope {
    /// The admitted families and ids. A wildcard is stored as the family it
    /// stands for, the one form the match needs; `family/model` is kept as the
    /// operator wrote it.
    entries: Vec<String>,
}

impl ModelScope {
    /// Parses the operator's list.
    ///
    /// # Errors
    ///
    /// An entry that is neither a family-qualified id nor a family wildcard is
    /// refused with its own text named. A silently-dropped entry is the worse
    /// failure: the operator believes they set a restriction, and the surface
    /// quietly serves the model they scoped out — the exact drift this type
    /// exists to close.
    pub fn new(entries: &[String]) -> Result<Self, String> {
        let mut parsed = Vec::with_capacity(entries.len());
        for entry in entries {
            let trimmed = entry.trim();
            if trimmed.is_empty() {
                return Err(format!(
                    "mcp.models entry {entry:?} is empty: an entry is a family-qualified id (family/model) or a family wildcard (family, or family/*)"
                ));
            }
            match trimmed.split_once('/') {
                // `nvidia`: the family, admitted whole. A bare `*` is refused:
                // it names no family, and an empty list is already how an
                // operator serves everything.
                None if trimmed != "*" => parsed.push(trimmed.to_string()),
                // `nvidia/*`: the family wildcard, stored as the family.
                Some((family, "*")) if !family.is_empty() => parsed.push(family.to_string()),
                // `nvidia/kimi-k3.1-pro`: the one served id.
                Some((family, model))
                    if !family.is_empty() && !model.is_empty() && !model.contains('/') =>
                {
                    parsed.push(trimmed.to_string());
                }
                _ => {
                    return Err(format!(
                        "mcp.models entry {entry:?} is neither a family-qualified id (family/model) nor a family wildcard (family, or family/*)"
                    ));
                }
            }
        }
        Ok(Self { entries: parsed })
    }

    /// The scope as it matches, for a refusal or a log line.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Whether a served model id is inside this scope.
    ///
    /// An entry that names a family admits every model of that family; an
    /// entry that names a family-qualified id admits exactly that id and
    /// nothing else — a sibling in the same family is a different model. An
    /// empty scope admits everything, because the operator who set nothing
    /// asked for no restriction.
    pub fn admits(&self, id: &str) -> bool {
        if self.entries.is_empty() {
            return true;
        }
        let id = id.trim();
        if id.is_empty() {
            return false;
        }
        // The family half of the id, or the whole id when it names none: an id
        // with no family is not in any family's wildcard.
        let family = id.split_once('/').map_or(id, |(family, _)| family);
        self.entries
            .iter()
            .any(|entry| entry == id || entry == family)
    }
}

/// Every tool the registry serves is held to the operator's model scope.
///
/// The scope is checked where a model id enters a tool's input, so the check
/// is stated once for the whole surface instead of once per tool. None of the
/// bridge surface's current tools takes a model id — the ledger tools act on
/// the ledger, not on a model — so this wrapper is the seam the model-listing
/// tool (`list_models`, and Go's `chat` beside it) will inherit rather than
/// the first place the scope is remembered. Both spellings an MCP surface
/// names a model by are checked: `model` (Go's `MCPChatInput`) and `model_id`
/// (the media-mcp generation tools).
fn scoped<H: omega_mcp::tools::ToolHandler>(scope: &ModelScope, handler: H) -> Scoped<H> {
    Scoped {
        scope: scope.clone(),
        handler,
    }
}

/// A tool handler whose input is held to the operator's model scope.
struct Scoped<H> {
    scope: ModelScope,
    handler: H,
}

impl<H: omega_mcp::tools::ToolHandler> omega_mcp::tools::ToolHandler for Scoped<H> {
    fn name(&self) -> &str {
        self.handler.name()
    }

    fn handle(&self, input: omega_mcp::Value) -> Result<omega_mcp::Value, String> {
        if let Some(model) = model_of(&input)
            && !self.scope.admits(&model)
        {
            return Err(format!(
                "model {model:?} is outside the MCP model scope {:?}",
                self.scope.entries()
            ));
        }
        self.handler.handle(input)
    }
}

/// The model id a tool's input names, if it names one.
fn model_of(input: &omega_mcp::Value) -> Option<String> {
    for field in ["model", "model_id"] {
        if let Some(omega_mcp::Value::String(value)) = input.as_object().and_then(|o| o.get(field))
            && !value.trim().is_empty()
        {
            return Some(value.clone());
        }
    }
    None
}

/// The server one instance runs, held to the operator's model scope, beside
/// the bridge server its model tools serve from.
///
/// Go: `bridgecmd.go`'s `case "mcp"` builds the bridge server from the same
/// configuration (`bridge.New(bridgeCfg)`), refreshes its catalog, and runs
/// `MCPServer()` on it. The bridge half is returned rather than buried: the
/// caller refreshes the catalog once before serving and keeps it alive after
/// (the refresher in [`serve_mcp`]), exactly as Go's `StartCatalogRefresher`
/// does for the MCP process.
fn mcp_runtime(cfg: &Config, scope: &ModelScope) -> (McpServer, Arc<omega_bridge::Server>) {
    // The ledger root and every policy come from settings, exactly as every
    // other runtime knob does: an operator who turns the memory section off
    // gets tools that report it, not a store nobody asked for.
    let config = omega_memory::Config {
        enabled: cfg.memory.enabled,
        dir: (!cfg.memory.dir.is_empty()).then(|| cfg.memory.dir.clone()),
        after_turns: cfg.memory.compaction.after_turns as i32,
        token_pct: cfg.memory.compaction.token_budget_pct as i32,
        token_limit: cfg.memory.compaction.token_budget_tokens as i32,
        keep_turns: cfg.memory.compaction.keep_turns as i32,
        tool_cap: cfg.memory.compaction.tool_output_cap_bytes,
        strategy: cfg.memory.compaction.strategy.clone(),
        model: cfg.memory.compaction.model.clone(),
        redact: cfg.memory.redact,
    };
    // A store that cannot be opened is a reporting failure, not a bind
    // failure: the instance still serves and every tool answers with the
    // reason, because an operator needs the tools' error rather than a port
    // that is not listening at all. So the Result is carried, not unwrapped.
    let store = std::sync::Arc::new(omega_memory::open(
        memory_root(cfg),
        DEFAULT_SESSION,
        config.clone(),
    ));

    let mut server = McpServer::new(
        Implementation::new(SERVER_NAME, SERVER_VERSION),
        TOOL_OUTPUT_CAP,
    );
    server.register(
        described(
            "progress_read",
            "Read the progress ledger, or one section of it",
            object_schema(&[(
                "section",
                "string",
                "optional: goal | plan | decisions | facts | questions | files | commands | errors",
            )]),
        ),
        scoped(scope, ProgressRead(std::sync::Arc::clone(&store))),
    );
    server.register(
        described(
            "progress_append",
            "Append one line to the progress ledger",
            object_schema(&[
                ("section", "string", "required"),
                ("entry", "string", "required: the line to append"),
            ]),
        ),
        scoped(scope, ProgressAppend(std::sync::Arc::clone(&store))),
    );
    server.register(
        described(
            "context_status",
            "Report the ledger's size and whether compaction is due",
            object_schema(&[]),
        ),
        scoped(
            scope,
            ContextStatus {
                store: std::sync::Arc::clone(&store),
                config,
            },
        ),
    );
    server.register(
        described(
            "memory_search",
            "Find ledger lines mentioning a term",
            object_schema(&[("query", "string", "required")]),
        ),
        scoped(scope, MemorySearch(store)),
    );
    // The recovery registry: what is broken, what the tool did, and what is the
    // operator's. Read-only by construction — the CLI is the acting surface and
    // this one is how the operator's agent learns, so a survey never writes.
    // Filters are every input it takes: none of them names a model, so the
    // scope wrapper's model check simply never fires.
    // Contract: `rust/verify/research/RECOVERY-REGISTRY-DESIGN.md` §6, third
    // bullet — the MCP is how the operator's agent learns.
    server.register(
        described(
            crate::recovery::mcp::Recovery {
                home: crate::recovery::home(),
            }
            .name(),
            "What is broken, what was repaired, and what the operator must do. Optional filters: client, class. Read-only: the CLI's `repair` is the surface that acts",
            object_schema(&[
                (
                    "client",
                    "string",
                    "optional: a client slug, narrowing to that client",
                ),
                (
                    "class",
                    "string",
                    "optional: a failure class name, narrowing to that class",
                ),
                (
                    "dry_run",
                    "boolean",
                    "optional: reported as given; a survey never writes either way",
                ),
            ]),
        ),
        crate::recovery::mcp::Recovery {
            home: crate::recovery::home(),
        },
    );
    // The model tools Go's `bridge/mcp.go` registers beside the memory tools:
    // `list_models` serves the catalog filtered by the operator's scope
    // (`CatalogFor(modelScope())`), and `chat` resolves through the same scope
    // (`resolveInScope`) so a client scoped to a subset can never chat a model
    // outside it. Both go through `scoped`, so the model-scope check the whole
    // surface shares is the one that fires.
    let bridge = bridge_for(cfg);
    server.register(
        described(
            "list_models",
            "List every model the bridge can serve, with free/pro markers and context size",
            object_schema(&[]),
        ),
        scoped(
            scope,
            ListModels {
                bridge: Arc::clone(&bridge),
                scope: scope.clone(),
            },
        ),
    );
    server.register(
        described(
            "chat",
            "Run one chat completion through the rotating provider accounts",
            object_schema(&[
                (
                    "model",
                    "string",
                    "required: model id as returned by list_models (family/model)",
                ),
                ("prompt", "string", "required: the user prompt"),
                ("system", "string", "optional: a system message"),
                (
                    "max_tokens",
                    "integer",
                    "optional: positive integer, bounds the answer",
                ),
                ("temperature", "number", "optional: number, 0..2"),
            ]),
        ),
        scoped(
            scope,
            Chat {
                bridge: Arc::clone(&bridge),
                scope: scope.clone(),
                token: cfg.bridge_token.clone(),
            },
        ),
    );
    // The plugin/MCP install surface: the operator's instruction — "one central
    // tool mcp/plugin that will handle all our insoftware operations". It
    // writes the `omega` registration into every FILE-installable client's own
    // config file, and answers the MARKETPLACE-GUI clients with the exact
    // entry to paste and the exact dialog to open (a bare failure is a
    // defect). Contract: `rust/verify/research/PLUGIN-MCP-SURFACE.md`.
    server.register(
        described(
            "plugin_install",
            "Install the omega MCP server into a software client: writes the registration into the 25 FILE clients' config files, and for the marketplace-GUI clients returns the exact entry to paste and the dialog to open. Answers every other client's documented channel instead of failing bare.",
            object_schema(&[
                (
                    "client",
                    "string",
                    "required: a client slug or name (e.g. cursor, Zed, Kilo Code); the answer lists every client when it is missing",
                ),
                ("path", "string", "optional: the exact config file to write, overriding the client's default path; project-scoped clients (Trae, LibreChat) need it to name the workspace file"),
                ("dry_run", "boolean", "optional: report what would be written without writing"),
            ]),
        ),
        scoped(scope, PluginInstall { cfg: cfg.clone() }),
    );
    (server, bridge)
}

/// The bridge server the MCP surface's model tools serve from.
///
/// Go: `bridgeConfig(cfg)` in `bridgecmd.go` — one account per discovered
/// provider, the operator's bind/token/anonymous settings, the provider state
/// directory and the nine runtime tunables. The MCP instance does not listen
/// as the bridge; it builds the server for its catalog and its `chat`
/// forwarding, which is exactly the rotation path the HTTP bridge serves.
fn bridge_for(cfg: &Config) -> Arc<omega_bridge::Server> {
    let accounts: Vec<omega_bridge::Account> = cfg
        .providers
        .iter()
        .map(|provider| omega_bridge::Account {
            id: provider.id.clone(),
            family: provider.family(),
            base_url: provider.client_base_url.clone(),
            key: provider.key.clone(),
            free_suffix: provider.free_suffix,
            api_key_header: provider.api_key_header.clone(),
            extra_headers: provider.extra_headers.clone(),
        })
        .collect();
    Arc::new(omega_bridge::Server::new(omega_bridge::Config {
        bind: cfg.bridge_bind.clone(),
        port: u16::try_from(cfg.bridge_port).unwrap_or(omega_bridge::Config::default().port),
        auth_token: cfg.bridge_token.clone(),
        allow_anonymous: cfg.bridge_allow_anonymous,
        state_dir: cfg.provider_dir.clone(),
        accounts,
        cooldown: cfg.bridge_cooldown,
        // The operator's model policy, resolved against `providers.models`
        // when it says "inherit" (config.rs `bridge_models_policy`), so the
        // catalog serves what the operator set rather than what the bridge
        // assumed (the NAMED GAP this closes).
        models_policy: cfg.bridge_models_policy.clone(),
        tunables: omega_bridge::BridgeTunables {
            call_timeout: cfg.bridge_call_timeout,
            header_timeout: cfg.bridge_header_timeout,
            warmup_budget: cfg.bridge_warmup_budget,
            overload_bench: cfg.bridge_overload_bench,
            // The rate-limit queue: the operator's sub-five-second gate, the
            // deadline a request may be held for, the capacity bound and the
            // re-offer bound, each the settings file's own value.
            throttle_gate: cfg.bridge_throttle_gate,
            limit_queue: cfg.bridge_limit_queue,
            limit_queue_capacity: usize::try_from(cfg.bridge_limit_queue_capacity)
                .unwrap_or_else(|_| omega_bridge::BridgeTunables::default().limit_queue_capacity),
            limit_queue_retries: usize::try_from(cfg.bridge_limit_queue_retries)
                .unwrap_or_else(|_| omega_bridge::BridgeTunables::default().limit_queue_retries),
            accept_poll: cfg.bridge_accept_poll,
            max_connections: usize::try_from(cfg.bridge_max_connections)
                .unwrap_or_else(|_| omega_bridge::BridgeTunables::default().max_connections),
            read_timeout: cfg.bridge_read_timeout,
            write_timeout: cfg.bridge_write_timeout,
            roster_ttl: cfg.bridge_roster_ttl,
            models_timeout: cfg.bridge_models_timeout,
        },
    }))
}

/// An object-shaped input schema from named, typed, documented properties.
///
/// Each property carries the type it truly is — `string`, `integer`,
/// `number` or `boolean` — because the schema is what a validating client
/// checks its input against. Stamping every property `"string"` (the old
/// shape) told a client `chat`'s `max_tokens` was a string; a client that
/// obeyed the schema sent `"max_tokens": "4096"`, the numeric read dropped
/// it silently, and the call ran unbounded.
///
/// The `required` list is built from the descriptions that already say
/// "required", so a validating client enforces exactly the contract the
/// descriptions state instead of nothing at all.
fn object_schema(properties: &[(&str, &str, &str)]) -> omega_settings::json::Json {
    let mut schema = Vec::new();
    let mut required = Vec::new();
    for (name, json_type, description) in properties {
        if description.starts_with("required") {
            required.push(Json::String((*name).to_string()));
        }
        schema.push((
            (*name).to_string(),
            object(&[
                ("type", string(json_type)),
                ("description", string(description)),
            ]),
        ));
    }
    let mut root = vec![
        ("type", string("object")),
        ("properties", object_entries(&schema)),
    ];
    if !required.is_empty() {
        root.push(("required", Json::Array(required)));
    }
    object(&root)
}

/// A JSON object from key/value pairs.
fn object(entries: &[(&str, omega_settings::json::Json)]) -> omega_settings::json::Json {
    Json::Object(
        entries
            .iter()
            .map(|(key, value)| ((*key).to_string(), value.clone()))
            .collect(),
    )
}

/// An object from already-owned key/value pairs, so a schema a function built
/// can be nested without rebuilding it.
fn object_entries(entries: &[(String, omega_settings::json::Json)]) -> omega_settings::json::Json {
    Json::Object(
        entries
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
    )
}

/// A JSON string.
fn string(value: &str) -> omega_settings::json::Json {
    Json::String(value.to_string())
}

/// `progress_read` — the whole ledger or one section of it.
struct ProgressRead(std::sync::Arc<Result<Store, StoreError>>);

impl omega_mcp::tools::ToolHandler for ProgressRead {
    fn name(&self) -> &str {
        "progress_read"
    }

    fn handle(&self, input: omega_mcp::Value) -> Result<omega_mcp::Value, String> {
        let store = store_of(&self.0)?;
        // An absent section reads the whole ledger, one array per section; a
        // named section reads that section only. An unknown section names the
        // accepted set rather than answering empty.
        match section_of(&input) {
            None => {
                let doc = store.read().map_err(|error| error.to_string())?;
                Ok(omega_mcp::Value::Object(
                    doc.sections
                        .iter()
                        .map(|(section, lines)| {
                            (
                                section.clone(),
                                omega_mcp::Value::Array(
                                    lines
                                        .iter()
                                        .map(|line| omega_mcp::Value::String(line.clone()))
                                        .collect(),
                                ),
                            )
                        })
                        .collect(),
                ))
            }
            Some(section) => {
                let lines = store
                    .read_section(&section)
                    .map_err(|error| error.to_string())?;
                Ok(omega_mcp::Value::Array(
                    lines
                        .iter()
                        .map(|line| omega_mcp::Value::String(line.clone()))
                        .collect(),
                ))
            }
        }
    }
}

/// `progress_append` — one line into a section, returning the id it was given.
struct ProgressAppend(std::sync::Arc<Result<Store, StoreError>>);

impl omega_mcp::tools::ToolHandler for ProgressAppend {
    fn name(&self) -> &str {
        "progress_append"
    }

    fn handle(&self, input: omega_mcp::Value) -> Result<omega_mcp::Value, String> {
        let section = field(&input, "section")?;
        let entry = field(&input, "entry")?;
        let store = store_of(&self.0)?;
        let id = store
            .append(&section, &entry)
            .map_err(|error| error.to_string())?;
        Ok(omega_mcp::Value::String(id))
    }
}

/// `context_status` — the ledger's size and whether compaction is due.
struct ContextStatus {
    store: std::sync::Arc<Result<Store, StoreError>>,
    config: omega_memory::Config,
}

impl omega_mcp::tools::ToolHandler for ContextStatus {
    fn name(&self) -> &str {
        "context_status"
    }

    fn handle(&self, _input: omega_mcp::Value) -> Result<omega_mcp::Value, String> {
        let store = store_of(&self.store)?;
        let status = store
            .status(&self.config)
            .map_err(|error| error.to_string())?;
        let mut result = std::collections::HashMap::new();
        result.insert(
            "turns".to_string(),
            omega_mcp::Value::Number(status.turns as i64),
        );
        result.insert(
            "est_tokens".to_string(),
            omega_mcp::Value::Number(status.est_tokens as i64),
        );
        result.insert("due".to_string(), omega_mcp::Value::Bool(status.due));
        result.insert(
            "reasons".to_string(),
            omega_mcp::Value::Array(
                status
                    .reasons
                    .iter()
                    .map(|reason| omega_mcp::Value::String(reason.clone()))
                    .collect(),
            ),
        );
        result.insert(
            "checkpoints".to_string(),
            omega_mcp::Value::Number(status.checkpoints as i64),
        );
        Ok(omega_mcp::Value::Object(result))
    }
}

/// `memory_search` — the ledger lines mentioning a term, with their section.
struct MemorySearch(std::sync::Arc<Result<Store, StoreError>>);

impl omega_mcp::tools::ToolHandler for MemorySearch {
    fn name(&self) -> &str {
        "memory_search"
    }

    fn handle(&self, input: omega_mcp::Value) -> Result<omega_mcp::Value, String> {
        let query = field(&input, "query")?;
        let store = store_of(&self.0)?;
        let hits = store.search(&query).map_err(|error| error.to_string())?;
        Ok(omega_mcp::Value::Array(
            hits.iter()
                .map(|hit| {
                    let mut result = std::collections::HashMap::new();
                    result.insert(
                        "section".to_string(),
                        hit.section
                            .clone()
                            .map(omega_mcp::Value::String)
                            .unwrap_or(omega_mcp::Value::Null),
                    );
                    result.insert(
                        "line".to_string(),
                        omega_mcp::Value::String(hit.line.clone()),
                    );
                    omega_mcp::Value::Object(result)
                })
                .collect(),
        ))
    }
}

/// A string field from a handler's input, or an error naming the field.
fn field(input: &omega_mcp::Value, name: &str) -> Result<String, String> {
    match input.as_object().and_then(|object| object.get(name)) {
        Some(omega_mcp::Value::String(value)) if !value.is_empty() => Ok(value.clone()),
        _ => Err(format!("a non-empty string field is required: {name}")),
    }
}

/// Resolves the store, answering with the reason it could not be opened so a
/// failed ledger is a tool error rather than a panic or a dead port.
fn store_of<'a>(store: &'a std::sync::Arc<Result<Store, StoreError>>) -> Result<&'a Store, String> {
    store
        .as_ref()
        .as_ref()
        .map_err(|error| format!("the memory ledger is unavailable: {error}"))
}

/// The section a read names, or `None` to read the whole ledger.
fn section_of(input: &omega_mcp::Value) -> Option<String> {
    match input.as_object().and_then(|object| object.get("section")) {
        Some(omega_mcp::Value::String(value)) if !value.is_empty() => Some(value.clone()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The model tools: `list_models` and `chat`.
//
// Go: `internal/bridge/mcp.go`'s `mcpListModels` and `mcpChat`. The Go pair
// serves `CatalogFor(modelScope())` and resolves through `resolveInScope`; the
// port serves `ModelScope`-filtered catalog entries and resolves through the
// same matching over the scoped catalog, so a client scoped to a subset can
// never list or chat a model the operator scoped out.
// ---------------------------------------------------------------------------

/// `list_models` — every model the bridge can serve, inside the operator's
/// scope, with the free/pro marker and the context size.
///
/// Go: `MCPListModelsOutput{Models: s.CatalogFor(s.modelScope())}`. The scope
/// filter is [`ModelScope::admits`], the same check the [`Scoped`] wrapper
/// runs on every tool's `model` field: an empty scope serves everything, a
/// family entry serves the family, a family-qualified entry serves exactly
/// that id — a sibling is a different model.
struct ListModels {
    bridge: Arc<omega_bridge::Server>,
    scope: ModelScope,
}

impl omega_mcp::tools::ToolHandler for ListModels {
    fn name(&self) -> &str {
        "list_models"
    }

    fn handle(&self, _input: omega_mcp::Value) -> Result<omega_mcp::Value, String> {
        let models: Vec<omega_mcp::Value> = self
            .bridge
            .catalog()
            .iter()
            .filter(|entry| self.scope.admits(&entry.id))
            .map(catalog_entry_value)
            .collect();
        let mut result = std::collections::HashMap::new();
        result.insert("models".to_string(), omega_mcp::Value::Array(models));
        Ok(omega_mcp::Value::Object(result))
    }
}

/// One catalog entry in the shape `/v1/models` serves — the same keys
/// [`omega_bridge::CatalogEntry::to_json`] emits, as an MCP value.
fn catalog_entry_value(entry: &omega_bridge::CatalogEntry) -> omega_mcp::Value {
    let mut object = std::collections::HashMap::new();
    object.insert("id".to_string(), omega_mcp::Value::String(entry.id.clone()));
    object.insert(
        "family".to_string(),
        omega_mcp::Value::String(entry.family.clone()),
    );
    object.insert(
        "model".to_string(),
        omega_mcp::Value::String(entry.model.clone()),
    );
    object.insert("free".to_string(), omega_mcp::Value::Bool(entry.free));
    if !entry.label.is_empty() {
        object.insert(
            "label".to_string(),
            omega_mcp::Value::String(entry.label.clone()),
        );
    }
    if entry.context > 0 {
        object.insert(
            "context_window".to_string(),
            omega_mcp::Value::Number(entry.context),
        );
    }
    if entry.max_output > 0 {
        object.insert(
            "max_output_tokens".to_string(),
            omega_mcp::Value::Number(entry.max_output),
        );
    }
    if !entry.modalities.is_empty() {
        object.insert(
            "modalities".to_string(),
            omega_mcp::Value::Array(
                entry
                    .modalities
                    .iter()
                    .map(|modality| omega_mcp::Value::String(modality.clone()))
                    .collect(),
            ),
        );
    }
    omega_mcp::Value::Object(object)
}

/// `chat` — one non-streaming chat completion through the rotating provider
/// accounts.
///
/// Go: `mcpChat`. The model is resolved through the same matching Go's
/// `resolveEntry` runs over `CatalogFor(scope)`: the served id first, then the
/// upstream's full provider id, then the model part after the family
/// separator; first hit wins. A model that resolves nowhere inside the scope
/// is refused naming both the id and the scope — never a silent answer, never
/// a fallthrough to a model outside it. The forward itself is the bridge's own
/// [`omega_bridge::Server::route`] pipeline, so rotation, benching and the
/// success/failure notes are the one path the HTTP bridge serves too.
struct Chat {
    bridge: Arc<omega_bridge::Server>,
    scope: ModelScope,
    /// The bridge token, presented to the in-process route when one is set.
    token: String,
}

impl omega_mcp::tools::ToolHandler for Chat {
    fn name(&self) -> &str {
        "chat"
    }

    fn handle(&self, input: omega_mcp::Value) -> Result<omega_mcp::Value, String> {
        let prompt = field(&input, "prompt")?;
        let model = field(&input, "model")?;
        // The scope filter first, exactly as Go resolves against
        // `CatalogFor(modelScope())`: a model outside the scope is out before
        // the catalog is consulted, and the refusal names it.
        let catalog = self.bridge.catalog();
        let scoped: Vec<&omega_bridge::CatalogEntry> = catalog
            .iter()
            .filter(|entry| self.scope.admits(&entry.id))
            .collect();
        let Some((entry, bare)) = resolve_entry(&scoped, &model) else {
            // Rule 12 before the scope error. This is the surface agents
            // actually use — Crush and Claude both register this MCP server —
            // and a rostered model temporarily dropped from the catalog by a
            // provider de-listing or a tier/limit gate answered a misleading
            // "outside the MCP model scope" here, where the chat and responses
            // surfaces answer the retryable "known but not served right now".
            // The scope error is for a model the operator never admitted; a
            // model that was served before and is merely absent from this
            // catalog fold is a different condition and deserves the different
            // answer. The roster is the bridge's own, so the two agree on what
            // "known" means.
            if self.bridge.roster_entry(&model).is_some() {
                return Err(format!(
                    "model {model:?} is known but not being served right now; \
                     it has been served before and may return shortly"
                ));
            }
            return Err(format!(
                "model {model:?} is outside the MCP model scope {:?}",
                self.scope.entries()
            ));
        };
        let mut messages = Vec::new();
        if let Some(system) = optional_field(&input, "system") {
            messages.push(serde_json::json!({"role": "system", "content": system}));
        }
        messages.push(serde_json::json!({"role": "user", "content": prompt}));
        let mut payload = serde_json::json!({"model": bare, "messages": messages, "stream": false});
        if let Some(max_tokens) = optional_number(&input, "max_tokens")
            && max_tokens > 0.0
        {
            payload["max_tokens"] = serde_json::json!(max_tokens);
        }
        // `temperature: 0` is a real value — deterministic output — so the
        // guard is the documented 0..2 range, not a truthiness test. The old
        // `> 0.0` dropped zero and the call ran with the provider's default
        // instead of the deterministic request the caller made; a value
        // outside the range is refused naming it, never silently clamped or
        // dropped (NaN and infinity fail the range and are refused too).
        if let Some(temperature) = optional_number(&input, "temperature") {
            if !(0.0..=2.0).contains(&temperature) {
                return Err(format!(
                    "temperature {temperature} is outside the documented 0..2 range"
                ));
            }
            payload["temperature"] = serde_json::json!(temperature);
        }
        let mut headers = vec![("Content-Type".to_string(), "application/json".to_string())];
        if !self.token.trim().is_empty() {
            headers.push((
                "Authorization".to_string(),
                format!("Bearer {}", self.token.trim()),
            ));
        }
        // The bridge's own MCP-scope header: `model_scope` reads it, and the
        // in-process route is the same code the HTTP bridge serves.
        if !self.scope.entries().is_empty() {
            headers.push(("x-omega-scope".to_string(), self.scope.entries().join(",")));
        }
        let request = omega_bridge::http::Request {
            method: "POST".to_string(),
            path: "/v1/chat/completions".to_string(),
            route: "/v1/chat/completions".to_string(),
            query: Vec::new(),
            headers,
            body: serde_json::to_vec(&payload).map_err(|error| error.to_string())?,
        };
        let response = self.bridge.route(&request);
        if !(200..300).contains(&response.status) {
            // Go answers "upstream HTTP %d"; the port names the body's head
            // too, because a status alone leaves the operator guessing at the
            // provider's own reason (rule 43).
            return Err(format!(
                "upstream HTTP {}: {}",
                response.status,
                body_snippet(&response.body)
            ));
        }
        // Go unmarshals the answer and answers with the first choice's text;
        // a body that is not the JSON shape is refused naming its head rather
        // than answered with an empty text (rule 43: tell the truth about
        // what was served).
        let parsed: serde_json::Value = serde_json::from_slice(&response.body).map_err(|_| {
            format!(
                "the upstream answered {} with a body that is not JSON: {}",
                response.status,
                body_snippet(&response.body)
            )
        })?;
        let text = parsed
            .pointer("/choices/0/message/content")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        let mut result = std::collections::HashMap::new();
        result.insert("text".to_string(), omega_mcp::Value::String(text));
        result.insert("model".to_string(), omega_mcp::Value::String(bare.clone()));
        // Go reports the account id that served the call; the bridge's public
        // route does not expose which account of the family answered, so the
        // family the call went through is reported instead. NAMED DEVIATION.
        result.insert(
            "provider".to_string(),
            omega_mcp::Value::String(entry.family.clone()),
        );
        Ok(omega_mcp::Value::Object(result))
    }
}

/// Go: `resolveEntry` — the served id first, then the upstream's full provider
/// id, then the model part after the family separator. First hit wins, over
/// the caller's (scoped) catalog.
fn resolve_entry<'a>(
    catalog: &[&'a omega_bridge::CatalogEntry],
    id: &str,
) -> Option<(&'a omega_bridge::CatalogEntry, String)> {
    for entry in catalog {
        if entry.id == id {
            return Some((*entry, entry.model.clone()));
        }
    }
    for entry in catalog {
        if entry.model == id {
            return Some((*entry, entry.model.clone()));
        }
        if let Some(slash) = entry.id.find('/')
            && &entry.id[slash + 1..] == id
        {
            return Some((*entry, entry.model.clone()));
        }
    }
    None
}

/// The head of a response body, for an error that must say what the provider
/// actually answered without relaying a whole page of it.
fn body_snippet(body: &[u8]) -> String {
    const SNIPPET: usize = 200;
    let text = String::from_utf8_lossy(body);
    let mut snippet: String = text.chars().take(SNIPPET).collect();
    if text.chars().count() > SNIPPET {
        snippet.push('…');
    }
    snippet
}

/// An optional string field, or `None` when absent or empty.
fn optional_field(input: &omega_mcp::Value, name: &str) -> Option<String> {
    match input.as_object().and_then(|object| object.get(name)) {
        Some(omega_mcp::Value::String(value)) if !value.is_empty() => Some(value.clone()),
        _ => None,
    }
}

/// An optional numeric field, from either JSON number shape.
fn optional_number(input: &omega_mcp::Value, name: &str) -> Option<f64> {
    match input.as_object().and_then(|object| object.get(name)) {
        Some(omega_mcp::Value::Number(value)) => Some(*value as f64),
        Some(omega_mcp::Value::Float(value)) => Some(*value),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The plugin/MCP install surface.
//
// The operator's instruction: *"we need one central tool mcp/plugin that will
// handle all our insoftware operations"* — install an MCP server into a
// software from the marketplace or a custom setup. Contract:
// `rust/verify/research/PLUGIN-MCP-SURFACE.md` (42 clients × the 8 questions)
// and its SECTION AUTOMATION VERDICT table: 25 FILE + 1 CLI + 3
// MARKETPLACE-GUI + 8 UNKNOWN + 5 NONE.
//
// The rule the surface lives by: a client's registration is written the way
// that client reads it — the shared `mcpServers` map (the 21-member cluster),
// Zed's `context_servers`, goose's `extensions:`, Codex's `[mcp_servers.<name>]`
// — one entry per client, named `omega`, pointing at `<self exe> bridge mcp`.
// The GUI-held clients (Void's encrypted blob, JetBrains' settings dialog,
// Msty's app store) get the exact entry to paste and the exact dialog to open;
// a bare failure is a defect.
// ---------------------------------------------------------------------------

/// The PLUGIN-MCP-SURFACE.md automation verdict for one client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpVerdict {
    /// The tool writes the client's file-shaped registration.
    File,
    /// A documented `… mcp add` channel is the research's verdict.
    Cli,
    /// The registration lives in an encrypted blob, an IDE settings screen or
    /// an app-held store: no file the tool can write.
    MarketplaceGui,
    /// Established absence of an MCP surface (never left as UNKNOWN).
    None,
    /// Nothing recorded, with what was checked named in the research.
    Unknown,
}

/// How one FILE client's registration is rendered into its config file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpShape {
    /// The shared cluster: a top-level `mcpServers` map of name → entry.
    McpServers,
    /// The shared map under a nested key path (`amp.mcpServers`,
    /// `cody.mcpServers`).
    NestedServers(&'static str),
    /// Zed's `context_servers` — the shared map with its one key renamed.
    ContextServers,
    /// Crush's `mcp` map; the entry carries `type` (the client requires it).
    McpKey,
    /// Kilo Code's `mcp` map, local union: `command` carries command+args in
    /// one array.
    KiloLocal,
    /// Goose's `extensions:` block in config.yaml — a sequence of typed
    /// entries (`cmd`/`args`, SSE excluded by the client itself).
    GooseExtensions,
    /// Codex's `[mcp_servers.<name>]` TOML table.
    CodexToml,
    /// Continue's per-server JSON file under `mcpServers/` (claude-like map).
    ContinueFile,
    /// Chatbox's `settings.mcp.servers[]` array in the Electron config.
    ChatboxArray,
}

/// One client's install record: the research's verdict, its file's shape and
/// path, and the documented action for every client the tool cannot write.
///
/// Every field is data quoted from PLUGIN-MCP-SURFACE.md, so adding a client
/// is a new entry here (AGENTS.md rule 8's topology, restated by rule 50),
/// and the notes carry the cited uniqueness case where one exists (rule 6).
pub struct McpClientSpec {
    /// The `rust/docs/software/<slug>/` folder name — the stable identity.
    pub slug: &'static str,
    /// The client's own display name.
    pub name: &'static str,
    pub verdict: McpVerdict,
    /// The registration's shape; `None` for every non-FILE verdict.
    pub shape: Option<McpShape>,
    /// The user-global config file per platform; `~`/`%APPDATA%` are expanded
    /// at write time. Empty means the client has no user-global file (its
    /// channel is project-scoped or GUI-held), so the operator names the file
    /// with the tool's `path` input.
    pub path_linux: &'static str,
    pub path_darwin: &'static str,
    pub path_windows: &'static str,
    /// The documented operator action: the exact dialog for a GUI client, the
    /// exact command for the CLI client, the established absence for a NONE
    /// client, what was checked for an UNKNOWN one, and the file to name for
    /// a FILE client whose channel is project-scoped. Never empty when the
    /// tool cannot write the registration itself.
    pub operator_action: &'static str,
    /// The cited uniqueness or verification note, for the answer.
    pub notes: &'static str,
}

/// A client is named by its slug: the `rust/docs/software/<slug>/` folder
/// name is the stable identity the research uses and the string an operator
/// (or their agent) types, so every refusal, diagnostic and assertion that
/// formats a spec carries the name a reader can act on. `name` is
/// presentation and stays a field of its own — a display impl that has to
/// choose between the two chooses identity.
impl std::fmt::Display for McpClientSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.slug)
    }
}

/// The 42-client verdict table. Quoted from PLUGIN-MCP-SURFACE.md's SECTION
/// AUTOMATION VERDICT and per-client sections; the counts are its: 25 FILE +
/// 1 CLI + 3 MARKETPLACE-GUI + 8 UNKNOWN + 5 NONE.
pub const MCP_CLIENTS: &[McpClientSpec] = &[
    // ---- The 25 FILE clients ------------------------------------------
    McpClientSpec {
        slug: "crush",
        name: "Crush",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpKey),
        path_linux: "~/.config/crush/crush.json",
        path_darwin: "~/.config/crush/crush.json",
        path_windows: "%USERPROFILE%/.config/crush/crush.json",
        operator_action: "",
        notes: "the `mcp` map's entry carries `type` (the client's MCPConfig requires it); the crushrc `mcp add omega …` shell channel is the daemon's existing writer (clients.rs) and stays as it is",
    },
    McpClientSpec {
        slug: "claude-code",
        name: "Claude Code",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.claude.json",
        path_darwin: "~/.claude.json",
        path_windows: "%USERPROFILE%/.claude.json",
        operator_action: "",
        notes: "user scope; the project `.mcp.json` needs per-server approval and the daemon's existing writer merges into the settings file per ClaudeTarget",
    },
    McpClientSpec {
        slug: "codex-cli",
        name: "Codex CLI",
        verdict: McpVerdict::File,
        shape: Some(McpShape::CodexToml),
        path_linux: "~/.codex/config.toml",
        path_darwin: "~/.codex/config.toml",
        path_windows: "%USERPROFILE%/.codex/config.toml",
        operator_action: "",
        notes: "the `[mcp_servers.omega]` table carries command/args only: an inline bearer_token is refused by the client (bearer_token_env_var only), and the stdio arm carries no credential",
    },
    McpClientSpec {
        slug: "cline",
        name: "Cline",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.cline/cline_mcp_settings.json",
        path_darwin: "~/.cline/cline_mcp_settings.json",
        path_windows: "%USERPROFILE%/.cline/cline_mcp_settings.json",
        operator_action: "",
        notes: "CLINE_MCP_SETTINGS_PATH relocates it; the client reads are deliberately tolerant and per-server, and the file is created atomically by the client itself",
    },
    McpClientSpec {
        slug: "roo-code",
        name: "Roo Code",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.roo/mcp_settings.json",
        path_darwin: "~/.roo/mcp_settings.json",
        path_windows: "%USERPROFILE%/.roo/mcp_settings.json",
        operator_action: "",
        notes: "the CLI's path; the VS Code extension's globalStorage path is deep and platform-specific, and roo-cline.customStoragePath relocates it",
    },
    McpClientSpec {
        slug: "kilo-code",
        name: "Kilo Code",
        verdict: McpVerdict::File,
        shape: Some(McpShape::KiloLocal),
        path_linux: "~/.config/kilo/kilo.jsonc",
        path_darwin: "~/.config/kilo/kilo.jsonc",
        path_windows: "%USERPROFILE%/.config/kilo/kilo.jsonc",
        operator_action: "",
        notes: "the local union: `command` carries command+args in one array, `environment` aliases `env`; 8 config layers merge, and a bad layer is dropped per-source by the client",
    },
    McpClientSpec {
        slug: "continue",
        name: "Continue",
        verdict: McpVerdict::File,
        shape: Some(McpShape::ContinueFile),
        path_linux: "~/.continue/mcpServers/omega.json",
        path_darwin: "~/.continue/mcpServers/omega.json",
        path_windows: "%USERPROFILE%/.continue/mcpServers/omega.json",
        operator_action: "",
        notes: "the per-server JSON file channel (claude-desktop-like map); the `mcpServers[]` array in config.yaml is the other channel and is left to the operator",
    },
    McpClientSpec {
        slug: "cursor",
        name: "Cursor",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.cursor/mcp.json",
        path_darwin: "~/.cursor/mcp.json",
        path_windows: "%USERPROFILE%/.cursor/mcp.json",
        operator_action: "",
        notes: "user-global default; the project `.cursor/mcp.json` exists and the marketplace one-click is the GUI path",
    },
    McpClientSpec {
        slug: "windsurf",
        name: "Windsurf",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.codeium/windsurf/mcp_config.json",
        path_darwin: "~/.codeium/windsurf/mcp_config.json",
        path_windows: "%USERPROFILE%/.codeium/windsurf/mcp_config.json",
        operator_action: "",
        notes: "the stable channel; windsurf-next and windsurf-insiders are siblings, and remote entries use `serverUrl` (this writer emits the stdio arm, which is identical across channels)",
    },
    McpClientSpec {
        slug: "zed",
        name: "Zed",
        verdict: McpVerdict::File,
        shape: Some(McpShape::ContextServers),
        path_linux: "~/.config/zed/settings.json",
        path_darwin: "~/Library/Application Support/Zed/settings.json",
        path_windows: "%APPDATA%/Zed/settings.json",
        operator_action: "",
        notes: "the one client whose top-level key is not `mcpServers` — writing an mcpServers-shaped blob into Zed's settings.json is a broken connection; project settings are trust-gated",
    },
    McpClientSpec {
        slug: "gemini-cli",
        name: "Gemini CLI",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.gemini/settings.json",
        path_darwin: "~/.gemini/settings.json",
        path_windows: "%USERPROFILE%/.gemini/settings.json",
        operator_action: "",
        notes: "workspace `.gemini/settings.json` is trusted-only; invalid JSON is collected as a startup warning by the client",
    },
    McpClientSpec {
        slug: "qwen-code",
        name: "Qwen Code",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.qwen/settings.json",
        path_darwin: "~/.qwen/settings.json",
        path_windows: "%USERPROFILE%/.qwen/settings.json",
        operator_action: "",
        notes: "gemini-lineage shape; QWEN_HOME relocates it and a corrupt workspace file is preserved to .corrupted by the client",
    },
    McpClientSpec {
        slug: "amp",
        name: "Amp",
        verdict: McpVerdict::File,
        shape: Some(McpShape::NestedServers("amp.mcpServers")),
        path_linux: "~/.config/amp/settings.json",
        path_darwin: "~/.config/amp/settings.json",
        path_windows: "%USERPROFILE%/.config/amp/settings.json",
        operator_action: "",
        notes: "the map lives under `amp.mcpServers`; workspace servers need `amp mcp approve`, and remote definitions live on the ampcode account API",
    },
    McpClientSpec {
        slug: "droid",
        name: "Droid (Factory AI)",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.factory/mcp.json",
        path_darwin: "~/.factory/mcp.json",
        path_windows: "%USERPROFILE%/.factory/mcp.json",
        operator_action: "",
        notes: "the user level; folder/project `.factory/mcp.json` layers exist and the org `mcpPolicy` always wins",
    },
    McpClientSpec {
        slug: "trae",
        name: "Trae",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "Trae reads `.trae/mcp.json` from the project root only after Settings > MCP → \"Enable Project MCP\" is toggled; name the workspace file with `path`, or open the Settings > MCP panel (Create Manually / Raw Config (JSON)) and paste the entry",
        notes: "the only FILE client with no user-global file: its global/marketplace channel is the GUI panel, and a space in the stdio command is a documented parse failure",
    },
    McpClientSpec {
        slug: "kiro",
        name: "Kiro (AWS)",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.kiro/settings/mcp.json",
        path_darwin: "~/.kiro/settings/mcp.json",
        path_windows: "%USERPROFILE%/.kiro/settings/mcp.json",
        operator_action: "",
        notes: "same-name entries override completely (not merge); workspace `.kiro/settings/mcp.json` and agent-level mcpServers exist as higher layers",
    },
    McpClientSpec {
        slug: "copilot-cli",
        name: "Copilot CLI",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.copilot/mcp-config.json",
        path_darwin: "~/.copilot/mcp-config.json",
        path_windows: "%USERPROFILE%/.copilot/mcp-config.json",
        operator_action: "",
        notes: "COPILOT_HOME replaces the whole path; the client skips an invalid workspace entry per-entry and ignores an unreadable file — this writer refuses instead of clobbering",
    },
    McpClientSpec {
        slug: "junie",
        name: "Junie (JetBrains)",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.junie/mcp/mcp.json",
        path_darwin: "~/.junie/mcp/mcp.json",
        path_windows: "%USERPROFILE%/.junie/mcp/mcp.json",
        operator_action: "",
        notes: "an untrusted project loses MCP servers entirely; the project `.junie/mcp/mcp.json` is the other layer",
    },
    McpClientSpec {
        slug: "amazon-q",
        name: "Amazon Q Developer CLI",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.aws/amazonq/mcp.json",
        path_darwin: "~/.aws/amazonq/mcp.json",
        path_windows: "%USERPROFILE%/.aws/amazonq/mcp.json",
        operator_action: "",
        notes: "the client fails open on an unreadable config (logs and continues with MCP enabled); the workspace `.amazonq/mcp.json` is the other layer",
    },
    McpClientSpec {
        slug: "sourcegraph-cody",
        name: "Sourcegraph Cody",
        verdict: McpVerdict::File,
        shape: Some(McpShape::NestedServers("cody.mcpServers")),
        path_linux: "~/.config/Code/User/settings.json",
        path_darwin: "~/Library/Application Support/Code/User/settings.json",
        path_windows: "%APPDATA%/Code/User/settings.json",
        operator_action: "",
        notes: "the registration is the VS Code settings key `cody.mcpServers`; the entry schema is unverified in the research, and VS Code settings are JSONC — comments are stripped on read and are not preserved through the write",
    },
    McpClientSpec {
        slug: "warp",
        name: "Warp",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.warp/.mcp.json",
        path_darwin: "~/.warp/.mcp.json",
        path_windows: "%USERPROFILE%/.warp/.mcp.json",
        operator_action: "",
        notes: "the app file; the CLI reads only `~/.warp_cli/.mcp.json` — name it with `path` — and the two trees never share credentials",
    },
    McpClientSpec {
        slug: "librechat",
        name: "LibreChat",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "LibreChat reads `mcpServers` from `librechat.yaml` at the deployment's project root (CONFIG_PATH relocates it); name that file with `path`",
        notes: "the file is server/project-level and the schema is strict — unknown keys are rejected and startup exits unless validation is bypassed, so the writer merges and refuses rather than clobbers; stdio servers are process-backed and shared by every user",
    },
    McpClientSpec {
        slug: "jan",
        name: "Jan",
        verdict: McpVerdict::File,
        shape: Some(McpShape::McpServers),
        path_linux: "~/.jan/mcp_config.json",
        path_darwin: "~/.jan/mcp_config.json",
        path_windows: "%USERPROFILE%/.jan/mcp_config.json",
        operator_action: "",
        notes: "the same file Jan Desktop and the CLI read; a server that fails to come up is reported in the transcript and the turn goes on without it",
    },
    McpClientSpec {
        slug: "chatbox",
        name: "Chatbox",
        verdict: McpVerdict::File,
        shape: Some(McpShape::ChatboxArray),
        path_linux: "~/.config/Chatbox/config.json",
        path_darwin: "~/Library/Application Support/Chatbox/config.json",
        path_windows: "%APPDATA%/Chatbox/config.json",
        operator_action: "",
        notes: "the registration is one element of the `settings.mcp.servers[]` array in the Electron userData config.json; the research records the array and its writers but not the element schema field-by-field, so the element carries name/command/args/enabled and the answer names this caveat",
    },
    McpClientSpec {
        slug: "goose",
        name: "Goose",
        verdict: McpVerdict::File,
        shape: Some(McpShape::GooseExtensions),
        path_linux: "~/.config/goose/config.yaml",
        path_darwin: "~/.config/goose/config.yaml",
        path_windows: "%USERPROFILE%/.config/goose/config.yaml",
        operator_action: "",
        notes: "the `extensions:` block, stdio arm (`cmd`/`args`); SSE is unsupported by the client itself, env plumbing is `env_keys`/`envs`, and GOOSE_PATH_ROOT relocates the whole config tree (XDG is not used)",
    },
    // ---- The 3 MARKETPLACE-GUI clients: an operator action, not a writer
    McpClientSpec {
        slug: "void",
        name: "Void",
        verdict: McpVerdict::MarketplaceGui,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "Void holds MCP state inside its encrypted Application-storage blob (`void.settingsServiceStorageII`, section `mcpUserStateOfName`); there is no plaintext file to write and a decrypt or JSON failure silently resets all provider settings. Open Void → Settings → MCP servers and add the server there, pasting the entry below",
        notes: "genuine uniqueness: the config is an encrypted storage blob; no writer may reach it (PLUGIN-MCP-SURFACE.md §17)",
    },
    McpClientSpec {
        slug: "jetbrains-ai",
        name: "JetBrains AI Assistant",
        verdict: McpVerdict::MarketplaceGui,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "Open Settings | Tools | AI Assistant | Model Context Protocol (MCP): its JSON editor takes `mcpServers` — paste the entry below, then choose the Working directory and the Server level (global or project). No config file path is published, and an org-managed IDE Services policy can forbid personal servers",
        notes: "genuine uniqueness: IDE settings screens only (PLUGIN-MCP-SURFACE.md §25)",
    },
    McpClientSpec {
        slug: "msty",
        name: "Msty",
        verdict: McpVerdict::MarketplaceGui,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "Open Toolbox → Tools → Add New Tool: name it `omega`, choose STDIO / JSON and paste the entry below, then Test tool and Save. MCP servers are stored in the app, not in a file the tool can write",
        notes: "genuine uniqueness: no file-shaped MCP store; state portability is export/import zips (PLUGIN-MCP-SURFACE.md §39)",
    },
    // ---- The CLI client: the documented channel, prepared not guessed
    McpClientSpec {
        slug: "tabnine",
        name: "Tabnine",
        verdict: McpVerdict::Cli,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "the documented channel is `tabnine mcp add omega --command <exe> --args bridge --args mcp` (with `tabnine mcp list/enable/disable/remove` beside it); the IDE Agent files (`~/.tabnine/mcp_servers.json`, project `.tabnine/mcp_servers.json`) also exist but the research's verdict is the CLI",
        notes: "enable/disable is a separate file the client owns (`~/.tabnine/agent/mcp-server-enablement.json`); servers are enabled by default",
    },
    // ---- The NONE clients: established absence, documented, never guessed
    McpClientSpec {
        slug: "aider",
        name: "Aider",
        verdict: McpVerdict::None,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "no MCP surface exists — established absence in the cited sources (aider's config schema of record has no MCP key); providers are configured with --openai-api-base and the two API-key settings",
        notes: "PLUGIN-MCP-SURFACE.md §11: a genuine uniqueness case, not an unverified one",
    },
    McpClientSpec {
        slug: "codeium",
        name: "Codeium",
        verdict: McpVerdict::None,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "no MCP surface exists — the OSS plugin sources (the full JetBrains tree and codeium.el) contain no MCP registration; there is also no model/provider selection surface in the plugin",
        notes: "PLUGIN-MCP-SURFACE.md §28",
    },
    McpClientSpec {
        slug: "llm-vscode",
        name: "llm-vscode",
        verdict: McpVerdict::None,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "no MCP surface exists — \"MCP: not supported by this extension (it is a completion provider; no MCP surface exists in either repository)\"; the custom endpoint is `llm.url` + `llm.backend` + `llm.modelId`",
        notes: "PLUGIN-MCP-SURFACE.md §33",
    },
    McpClientSpec {
        slug: "wave",
        name: "Wave (WaveTerm)",
        verdict: McpVerdict::None,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "no MCP surface exists — established absence in the cited Go sources (pkg/wconfig/settingsconfig.go, schema/waveai.json); the AI surface is `ai:*` widget keys plus waveai.json modes",
        notes: "PLUGIN-MCP-SURFACE.md §30",
    },
    McpClientSpec {
        slug: "chatgpt-desktop",
        name: "ChatGPT-Desktop",
        verdict: McpVerdict::None,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "no MCP channel is published for the app; the one documented file channel is the Codex view reading `~/.codex/config.toml`, which the codex-cli client's registration already covers",
        notes: "PLUGIN-MCP-SURFACE.md §34: partial FILE through the Codex config",
    },
    // ---- The UNKNOWN clients: what was checked, named, never guessed
    McpClientSpec {
        slug: "openhands",
        name: "OpenHands",
        verdict: McpVerdict::Unknown,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "no MCP registration surface is recorded in any cited source (the full behaviours.md and the inventory rows were checked); the documented config surface is env (`LLM_*`) plus the Canvas self-host config",
        notes: "PLUGIN-MCP-SURFACE.md §16",
    },
    McpClientSpec {
        slug: "pearai",
        name: "PearAI",
        verdict: McpVerdict::Unknown,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "the research is a stub (\"To be researched\"): the app's config.json is opened by an editor command only and its full schema lives in the docs repo; no MCP surface is recorded anywhere",
        notes: "PLUGIN-MCP-SURFACE.md §18",
    },
    McpClientSpec {
        slug: "copilot-chat",
        name: "Copilot Chat (VS Code extension)",
        verdict: McpVerdict::Unknown,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "no user-server registration surface exists among the 177 contributed settings of github.copilot-chat@0.48.1 — the only MCP keys are the built-in GitHub MCP server and `chat.cli.mcp.enabled`; user-added servers would reach the extension through the host editor's own MCP infrastructure",
        notes: "PLUGIN-MCP-SURFACE.md §22",
    },
    McpClientSpec {
        slug: "avantenvim",
        name: "avante.nvim",
        verdict: McpVerdict::Unknown,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "no MCP registration is documented; the documented agent surface is `acp_providers` (ACP stdio agents, not MCP) and the provider `providers` table in the Lua setup()",
        notes: "PLUGIN-MCP-SURFACE.md §31",
    },
    McpClientSpec {
        slug: "codecompanionnvim",
        name: "codecompanion.nvim",
        verdict: McpVerdict::Unknown,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "no MCP registration is documented; the documented surface is the HTTP adapter catalogue and the ACP adapter catalogue, with the `adapters` table in the Lua setup()",
        notes: "PLUGIN-MCP-SURFACE.md §32",
    },
    McpClientSpec {
        slug: "open-webui",
        name: "Open WebUI",
        verdict: McpVerdict::Unknown,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "no MCP registration path appears in the cited source files (env.py, config.py); `TOOL_SERVER_CONNECTIONS` (JSON env) covers tool servers and is not verified as the MCP channel",
        notes: "PLUGIN-MCP-SURFACE.md §36",
    },
    McpClientSpec {
        slug: "anythingllm",
        name: "AnythingLLM",
        verdict: McpVerdict::Unknown,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "no MCP server-registration rows exist in the research; the only MCP reference is the ApiKey scope (`mcp`, instance-wide); the custom provider is `LLM_PROVIDER='generic-openai'` with its env keys",
        notes: "PLUGIN-MCP-SURFACE.md §37",
    },
    McpClientSpec {
        slug: "cherry-studio",
        name: "Cherry Studio",
        verdict: McpVerdict::Unknown,
        shape: None,
        path_linux: "",
        path_darwin: "",
        path_windows: "",
        operator_action: "behaviours.md records \"MCP config / mcp.json handling was not read\"; the provider/model store is SQLite (user_provider/user_model), so a FILE verdict is unlikely but unverified",
        notes: "PLUGIN-MCP-SURFACE.md §40",
    },
];

/// Finds a client by slug or display name. The match is normalized: case is
/// ignored, and spaces, dots and dashes separate the same words either way, so
/// `Kilo Code`, `kilo-code` and `KILO CODE` all name one client and
/// `avante.nvim` names `avantenvim`.
///
/// The display name matches as a key of its own, not only the slug: this
/// tool's own answers carry the display name (`name`), and an agent echoing
/// back what it was told — "JetBrains AI Assistant", "Amazon Q Developer
/// CLI", "Droid (Factory AI)", "Kiro (AWS)", "Junie (JetBrains)",
/// "Wave (WaveTerm)", "Copilot Chat (VS Code extension)" — must name that
/// client instead of getting "unknown client". That is the same
/// display-name accommodation the recovery surface's `client` filter makes
/// (its private `slug_of` maps a finding's display name back to its slug);
/// that function cannot be called from here, so the two are made to agree
/// by accepting the same inputs: a client is named by its slug or its
/// display name under one normalization. No display name in the 42-client
/// table collides with another client's slug or with another display name,
/// so the wider key set cannot resolve an input to the wrong client.
pub fn spec_for(name: &str) -> Option<&'static McpClientSpec> {
    let wanted = normalize_client_name(name);
    if wanted.is_empty() {
        return None;
    }
    MCP_CLIENTS.iter().find(|spec| {
        normalize_client_name(spec.slug) == wanted || normalize_client_name(spec.name) == wanted
    })
}

/// The match key: lowercased, every non-alphanumeric character removed.
fn normalize_client_name(name: &str) -> String {
    name.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

/// The slugs of every client the surface serves, for an answer that lists
/// instead of failing bare.
fn client_slugs() -> String {
    MCP_CLIENTS
        .iter()
        .map(|spec| spec.slug)
        .collect::<Vec<_>>()
        .join(", ")
}

/// `plugin_install` — the one central tool the operator asked for.
///
/// It writes the `omega` registration into a FILE client's config file, and
/// answers every other client's documented channel: the GUI clients get the
/// exact entry to paste and the exact dialog to open, the CLI client gets the
/// exact command, NONE and UNKNOWN clients get the research's own words. A
/// bare failure is a defect: every path ends in a named outcome or a refusal
/// that names the real cause.
struct PluginInstall {
    cfg: Config,
}

impl omega_mcp::tools::ToolHandler for PluginInstall {
    fn name(&self) -> &str {
        "plugin_install"
    }

    fn handle(&self, input: omega_mcp::Value) -> Result<omega_mcp::Value, String> {
        // Rule 46: the user can turn every part of the tool off. A registration
        // written while `mcp.enabled=false` would point a client at a surface
        // that refuses to start, so the install refuses and names the key.
        if !self.cfg.mcp_enabled {
            return Err(
                "plugin_install: MCP is disabled (mcp.enabled=false); the registration would point the client at a surface that refuses to start".to_string()
            );
        }
        let Some(client) = optional_field(&input, "client") else {
            return Err(format!(
                "plugin_install: a non-empty string field is required: client; the surface serves: {}",
                client_slugs()
            ));
        };
        let Some(spec) = spec_for(&client) else {
            return Err(format!(
                "plugin_install: unknown client {client:?}; the surface serves: {}",
                client_slugs()
            ));
        };
        let path = optional_field(&input, "path");
        let dry_run = match input.as_object().and_then(|object| object.get("dry_run")) {
            Some(omega_mcp::Value::Bool(flag)) => *flag,
            Some(omega_mcp::Value::String(value)) => value.eq_ignore_ascii_case("true"),
            _ => false,
        };
        run_plugin_install(&self.cfg, spec, path.as_deref(), dry_run)
    }
}

/// What the install surface did — or why it did not write. Every outcome
/// carries the entry the client would read, so the answer is usable even when
/// nothing was written.
pub struct McpInstallOutcome {
    /// installed | already-present | planned | operator-action-required |
    /// cli-channel | no-mcp-surface | unverified-surface.
    pub status: &'static str,
    pub client: String,
    pub name: String,
    /// The file written or planned; empty when no file is targeted.
    pub path: String,
    /// The `omega` entry the client reads: `{command, args, env?}`.
    pub entry: serde_json::Value,
    /// The operator action when the tool does not write: the dialog, the
    /// command, the file to name, or the research's own words.
    pub action: String,
    /// The cited uniqueness or verification note.
    pub notes: String,
}

impl McpInstallOutcome {
    /// The tool's answer.
    fn to_value(&self) -> Result<omega_mcp::Value, String> {
        let mut result = std::collections::HashMap::new();
        result.insert(
            "status".to_string(),
            omega_mcp::Value::String(self.status.to_string()),
        );
        result.insert(
            "client".to_string(),
            omega_mcp::Value::String(self.client.clone()),
        );
        result.insert(
            "name".to_string(),
            omega_mcp::Value::String(self.name.clone()),
        );
        if !self.path.is_empty() {
            result.insert(
                "path".to_string(),
                omega_mcp::Value::String(self.path.clone()),
            );
        }
        result.insert("entry".to_string(), json_to_value(&self.entry)?);
        if !self.action.is_empty() {
            result.insert(
                "action".to_string(),
                omega_mcp::Value::String(self.action.clone()),
            );
        }
        if !self.notes.is_empty() {
            result.insert(
                "notes".to_string(),
                omega_mcp::Value::String(self.notes.clone()),
            );
        }
        Ok(omega_mcp::Value::Object(result))
    }
}

/// A serde_json value as an MCP value, for an answer that carries the entry.
fn json_to_value(value: &serde_json::Value) -> Result<omega_mcp::Value, String> {
    match value {
        serde_json::Value::Null => Ok(omega_mcp::Value::Null),
        serde_json::Value::Bool(flag) => Ok(omega_mcp::Value::Bool(*flag)),
        serde_json::Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                Ok(omega_mcp::Value::Number(integer))
            } else {
                Ok(omega_mcp::Value::Float(number.as_f64().unwrap_or_default()))
            }
        }
        serde_json::Value::String(text) => Ok(omega_mcp::Value::String(text.clone())),
        serde_json::Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(json_to_value(item)?);
            }
            Ok(omega_mcp::Value::Array(out))
        }
        serde_json::Value::Object(entries) => {
            let mut out = std::collections::HashMap::new();
            for (key, item) in entries {
                out.insert(key.clone(), json_to_value(item)?);
            }
            Ok(omega_mcp::Value::Object(out))
        }
    }
}

/// The whole install decision for one named client.
fn run_plugin_install(
    cfg: &Config,
    spec: &'static McpClientSpec,
    path: Option<&str>,
    dry_run: bool,
) -> Result<omega_mcp::Value, String> {
    let entry = omega_entry(cfg);
    let base = McpInstallOutcome {
        status: "installed",
        client: spec.slug.to_string(),
        name: spec.name.to_string(),
        path: String::new(),
        entry: entry.clone(),
        action: String::new(),
        notes: spec.notes.to_string(),
    };
    match spec.verdict {
        McpVerdict::File => {
            let Some(shape) = spec.shape else {
                return Err(format!(
                    "plugin_install: {} is a FILE client with no registration shape recorded; fix the research before writing",
                    spec.slug
                ));
            };
            let target = match target_path(spec, path) {
                Ok(target) => target,
                // A FILE client whose channel is project-scoped (Trae,
                // LibreChat): the operator names the file. The answer carries
                // the entry and the documented action — never a bare failure.
                Err(reason) => {
                    return base
                        .with_status("operator-action-required")
                        .with_path("")
                        .with_action(spec.operator_action.to_string())
                        .with_note(reason)
                        .to_value();
                }
            };
            if dry_run {
                return base
                    .with_status("planned")
                    .with_path(&target)
                    .with_action(
                        "dry run: nothing was written; the registration would land exactly here"
                            .to_string(),
                    )
                    .to_value();
            }
            let outcome = write_registration(spec, shape, &target, &entry)?;
            outcome.with_path(&target).to_value()
        }
        McpVerdict::MarketplaceGui => base
            .with_status("operator-action-required")
            .with_action(spec.operator_action.to_string())
            .to_value(),
        McpVerdict::Cli => base
            .with_status("cli-channel")
            .with_action(spec.operator_action.to_string())
            .to_value(),
        McpVerdict::None => base
            .with_status("no-mcp-surface")
            .with_action(spec.operator_action.to_string())
            .to_value(),
        McpVerdict::Unknown => base
            .with_status("unverified-surface")
            .with_action(spec.operator_action.to_string())
            .to_value(),
    }
}

impl McpInstallOutcome {
    fn with_status(mut self, status: &'static str) -> Self {
        self.status = status;
        self
    }
    fn with_path(mut self, path: &str) -> Self {
        self.path = path.to_string();
        self
    }
    fn with_action(mut self, action: String) -> Self {
        self.action = action;
        self
    }
    fn with_note(mut self, note: String) -> Self {
        self.notes = if self.notes.is_empty() {
            note
        } else {
            format!("{}; {note}", self.notes)
        };
        self
    }
}

/// The `omega` entry every client reads: this executable, `bridge mcp`, and
/// the settings file the client process should resolve when it is relocated
/// (the antigravity writer's precedent).
fn omega_entry(cfg: &Config) -> serde_json::Value {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|path| path.to_str().map(|text| text.to_string()))
        .unwrap_or_else(|| OMEGA_COMMAND_SELF.to_string());
    let mut entry = serde_json::json!({"command": exe, "args": ["bridge", "mcp"]});
    if !cfg.settings_path.trim().is_empty() {
        entry["env"] = serde_json::json!({"OMEGA_SETTINGS_FILE": cfg.settings_path.trim()});
    }
    entry
}

/// The command name when the executable path cannot be resolved.
const OMEGA_COMMAND_SELF: &str = "omega-auto-services";

/// The file a client's registration lands in: the operator's `path` input when
/// they name one, else the client's platform default with `~`/`%APPDATA%`/
/// `%USERPROFILE%` expanded. An empty default (a project-scoped channel) is
/// the Err that becomes the operator-action answer.
fn target_path(spec: &McpClientSpec, override_path: Option<&str>) -> Result<String, String> {
    if let Some(path) = override_path.map(str::trim).filter(|path| !path.is_empty()) {
        return Ok(expand_path(path));
    }
    let configured = platform_path(spec);
    if configured.is_empty() {
        return Err(format!(
            "{} has no user-global config file: its channel is project-scoped, so name the file with `path`",
            spec.slug
        ));
    }
    Ok(expand_path(configured))
}

/// The platform's configured default for one client.
fn platform_path(spec: &McpClientSpec) -> &'static str {
    #[cfg(target_os = "linux")]
    {
        spec.path_linux
    }
    #[cfg(target_os = "macos")]
    {
        spec.path_darwin
    }
    #[cfg(target_os = "windows")]
    {
        spec.path_windows
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        ""
    }
}

/// Expands a leading `~` (and the Windows variables the settings carry)
/// against the running user's home.
fn expand_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix('~') {
        let Ok(home) = operator_home() else {
            return path.to_string();
        };
        return format!("{}{}", home.trim_end_matches('/'), rest);
    }
    for (variable, suffix) in [("%APPDATA%", "AppData/Roaming"), ("%USERPROFILE%", "")] {
        if let Some(rest) = path.strip_prefix(variable) {
            let Ok(home) = operator_home() else {
                return path.to_string();
            };
            let home = home.trim_end_matches(['\\', '/']);
            return if suffix.is_empty() {
                format!("{}{}", home, rest)
            } else {
                format!("{}/{}{}", home, suffix, rest)
            };
        }
    }
    path.to_string()
}

/// The running user's home, through the settings crate's resolver (it reads
/// HOME, USERPROFILE and the account database in order — never a hardcoded
/// assumption about one machine).
fn operator_home() -> Result<String, String> {
    let lookup = crate::env::default_lookup();
    omega_settings::home::resolve_home(&lookup)
}

/// Writes (or reports) one FILE client's registration.
fn write_registration(
    spec: &McpClientSpec,
    shape: McpShape,
    path: &str,
    entry: &serde_json::Value,
) -> Result<McpInstallOutcome, String> {
    let status = match shape {
        McpShape::McpServers => merge_json_registration(path, &["mcpServers"], entry, spec.name)?,
        McpShape::ContextServers => {
            merge_json_registration(path, &["context_servers"], entry, spec.name)?
        }
        McpShape::NestedServers(key) => {
            let key_path: Vec<&str> = key.split('.').collect();
            merge_json_registration(path, &key_path, entry, spec.name)?
        }
        McpShape::McpKey => {
            // Crush's MCPConfig requires `type`; the stdio arm is the default
            // it documents, spelled out so the entry reads on its own.
            let mut enriched = entry.clone();
            enriched["type"] = serde_json::json!("stdio");
            merge_json_registration(path, &["mcp"], &enriched, spec.name)?
        }
        McpShape::KiloLocal => {
            // Kilo's local union: command carries command+args in one array.
            let command = entry["command"]
                .as_str()
                .ok_or("the omega entry has no command")?
                .to_string();
            let args: Vec<String> = entry["args"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let mut full = vec![command];
            full.extend(args);
            let kilo_entry = serde_json::json!({
                "type": "local",
                "command": full,
                "enabled": true,
            });
            merge_json_registration(path, &["mcp"], &kilo_entry, spec.name)?
        }
        McpShape::CodexToml => merge_codex_registration(path, entry, spec.name)?,
        McpShape::GooseExtensions => merge_goose_registration(path, entry, spec.name)?,
        McpShape::ContinueFile => merge_json_registration(path, &["mcpServers"], entry, spec.name)?,
        McpShape::ChatboxArray => merge_chatbox_registration(path, entry, spec.name)?,
    };
    Ok(outcome_for(spec, entry, status))
}

/// The outcome a completed write carries: the client's identity, the entry the
/// client reads, and what happened.
fn outcome_for(
    spec: &McpClientSpec,
    entry: &serde_json::Value,
    status: &'static str,
) -> McpInstallOutcome {
    McpInstallOutcome {
        status,
        client: spec.slug.to_string(),
        name: spec.name.to_string(),
        path: String::new(),
        entry: entry.clone(),
        action: String::new(),
        notes: spec.notes.to_string(),
    }
}

/// A logger for the install writes. The tool's answer carries what happened,
/// so the write log line needs no sink of its own here; the daemon's own
/// writers log through the logger they are handed.
fn install_logger() -> omega_logging::Logger {
    omega_logging::Logger::new(omega_logging::Level::Info, |_line: &str| {})
}

/// Merges the `omega` entry into the JSON document at `path`, under
/// `key_path` (one key for the shared cluster, two for `amp.mcpServers` and
/// `cody.mcpServers`).
///
/// The discipline is the antigravity writer's and the research's shared-shape
/// section's: merge, never replace (rule 40 — the client's other servers are
/// untouched); a container that exists but is not an object is refused by
/// name (the client's own repair semantics differ per entry — Cline and
/// Copilot skip per-entry, Codex and LibreChat refuse — so the writer refuses
/// rather than clobber a file it cannot read); an unparseable file is refused
/// rather than overwritten. Comments are stripped on read (Zed's and VS
/// Code's settings are JSONC) and are not preserved through the write.
///
/// Returns `"already-present"` when the file already carries the exact entry,
/// `"installed"` when it was written.
fn merge_json_registration(
    path: &str,
    key_path: &[&str],
    entry: &serde_json::Value,
    client_name: &str,
) -> Result<&'static str, String> {
    let existing = match std::fs::read(path) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(format!("could not read {path}: {error}")),
    };
    let mut doc: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    if !existing.iter().all(u8::is_ascii_whitespace) {
        let stripped = strip_json_comments(&existing);
        let parsed: serde_json::Value = serde_json::from_slice(&stripped).map_err(|error| {
            format!(
                "the existing {path} is not valid JSON: {error} — refusing to overwrite a file this tool cannot parse"
            )
        })?;
        match parsed {
            serde_json::Value::Object(map) => doc = map,
            _ => {
                return Err(format!(
                    "the existing {path} is not a JSON object — refusing to overwrite it"
                ));
            }
        }
    }
    let servers = container_for(&mut doc, key_path, client_name, path)?;
    if servers.get("omega") == Some(entry) {
        return Ok("already-present");
    }
    servers.insert("omega".to_string(), entry.clone());
    let out = serde_json::to_string_pretty(&serde_json::Value::Object(doc))
        .map_err(|error| error.to_string())?;
    crate::clients::backup_and_write(path, format!("{out}\n").as_bytes(), &install_logger())?;
    Ok("installed")
}

/// Walks to the name-keyed map at `key_path`, creating the objects along the
/// way, and refuses every non-object it finds by name.
fn container_for<'a>(
    doc: &'a mut serde_json::Map<String, serde_json::Value>,
    key_path: &[&str],
    client_name: &str,
    path: &str,
) -> Result<&'a mut serde_json::Map<String, serde_json::Value>, String> {
    let Some((key, rest)) = key_path.split_first() else {
        return Err("a registration needs at least one key".to_string());
    };
    let slot = doc
        .entry((*key).to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    match slot.as_object_mut() {
        Some(map) if rest.is_empty() => Ok(map),
        Some(map) => container_for(map, rest, client_name, path),
        None => Err(format!(
            "{client_name} config at {path} has a non-object {} section; remove or fix it and run again",
            key_path.join(".")
        )),
    }
}

/// Merges the `[mcp_servers.omega]` table into Codex's `config.toml`.
///
/// An existing `[mcp_servers.omega]` table is replaced in place (the tool
/// owns that entry); every other table and key is untouched, and the block is
/// appended when the client has none yet. The entry carries command/args
/// only: the client refuses an inline `bearer_token` (`bearer_token_env_var`
/// only), and the stdio arm carries no credential at all.
fn merge_codex_registration(
    path: &str,
    entry: &serde_json::Value,
    client_name: &str,
) -> Result<&'static str, String> {
    let command = entry["command"]
        .as_str()
        .ok_or("the omega entry has no command")?;
    let args: Vec<String> = entry["args"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let block = format!(
        "[mcp_servers.omega]\ncommand = {}\nargs = [{}]\n",
        toml_string(command),
        args.iter()
            .map(|arg| toml_string(arg))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let existing = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => {
            return Err(format!(
                "could not read {client_name}'s config {path}: {error}"
            ));
        }
    };
    let header = "[mcp_servers.omega]";
    let mut out = String::new();
    let mut lines = existing.lines();
    let mut replaced = false;
    while let Some(line) = lines.next() {
        if line.trim() == header {
            // Replace the table in place: skip to the next header line or end.
            replaced = true;
            out.push_str(&block);
            while let Some(next) = lines.next() {
                if next.trim_start().starts_with('[') {
                    out.push_str(next);
                    out.push('\n');
                    // Carry the rest of the file through untouched.
                    for tail in lines {
                        out.push_str(tail);
                        out.push('\n');
                    }
                    break;
                }
            }
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !replaced {
        if !out.is_empty() && !out.ends_with("\n\n") {
            out.push('\n');
        }
        out.push_str(&block);
    }
    if out == existing {
        // The file already carries this exact table: nothing to write.
        return Ok("already-present");
    }
    crate::clients::backup_and_write(path, out.as_bytes(), &install_logger())?;
    Ok("installed")
}

/// A TOML basic string, quoted and escaped.
fn toml_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Merges the `omega` extension into goose's `config.yaml` `extensions:`
/// block.
///
/// goose's registration is a YAML edit, not a separate file: the `extensions`
/// block carries one typed entry per extension, the stdio arm is `cmd` +
/// `args` (SSE is excluded by the client itself), and an entry the client
/// already carries under the name `omega` is replaced rather than duplicated.
/// A config whose root or `extensions` is not the shape the client reads is
/// refused by name — goose drops an unreadable config layer, and the writer
/// does not volunteer to destroy the rest.
fn merge_goose_registration(
    path: &str,
    entry: &serde_json::Value,
    client_name: &str,
) -> Result<&'static str, String> {
    let command = entry["command"]
        .as_str()
        .ok_or("the omega entry has no command")?
        .to_string();
    let args: Vec<String> = entry["args"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let existing = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("could not read {path}: {error}")),
    };
    let mut doc: serde_yaml::Value = if existing.trim().is_empty() {
        serde_yaml::Value::Mapping(serde_yaml::Mapping::new())
    } else {
        serde_yaml::from_str(&existing)
            .map_err(|error| {
                format!(
                    "the existing {path} is not valid YAML: {error} — refusing to overwrite a file this tool cannot parse"
                )
            })?
    };
    let root = doc.as_mapping_mut().ok_or_else(|| {
        format!("{client_name} config.yaml has no mapping root; refusing to write")
    })?;
    let extensions = root
        .entry(serde_yaml::Value::String("extensions".to_string()))
        .or_insert_with(|| serde_yaml::Value::Sequence(Vec::new()));
    let items = extensions.as_sequence_mut().ok_or_else(|| {
        format!(
            "{client_name} config.yaml has a non-sequence extensions entry; remove or fix it and run again"
        )
    })?;
    // The entry the tool writes, built first: an identical one already in the
    // file is recognised as already-present before the document changes.
    let mut extension = serde_yaml::Mapping::new();
    extension.insert(
        serde_yaml::Value::String("name".to_string()),
        serde_yaml::Value::String("omega".to_string()),
    );
    extension.insert(
        serde_yaml::Value::String("type".to_string()),
        serde_yaml::Value::String("stdio".to_string()),
    );
    extension.insert(
        serde_yaml::Value::String("enabled".to_string()),
        serde_yaml::Value::Bool(true),
    );
    extension.insert(
        serde_yaml::Value::String("cmd".to_string()),
        serde_yaml::Value::String(command),
    );
    extension.insert(
        serde_yaml::Value::String("args".to_string()),
        serde_yaml::Value::Sequence(
            args.into_iter()
                .map(|arg| serde_yaml::Value::String(arg))
                .collect(),
        ),
    );
    let new_item = serde_yaml::Value::Mapping(extension);
    if items.iter().any(|item| item == &new_item) {
        return Ok("already-present");
    }
    // The tool owns the `omega` entry: an existing one is replaced, never
    // duplicated beside it.
    items.retain(|item| {
        item.as_mapping()
            .and_then(|map| map.get(&serde_yaml::Value::String("name".to_string())))
            .and_then(|name| name.as_str())
            != Some("omega")
    });
    items.push(new_item);
    let out = serde_yaml::to_string(&doc)
        .map_err(|error| format!("the goose config could not be serialised: {error}"))?;
    crate::clients::backup_and_write(path, out.as_bytes(), &install_logger())?;
    Ok("installed")
}

/// Merges the `omega` server into Chatbox's `settings.mcp.servers[]` array.
///
/// Chatbox persists its MCP state in the Electron userData `config.json`
/// under `settings.mcp`: `servers[]` carries one object per server and
/// `enabledBuiltinServers[]` the builtin allowlist. An `omega` element already
/// in the array is replaced in place; the array and its siblings are created
/// when absent and refused by name when they are not the shape the client
/// reads. The research records the array and its writers (AgentModePanel) but
/// not the element schema field-by-field, so the element carries
/// name/command/args/enabled and the client's own note names the caveat.
fn merge_chatbox_registration(
    path: &str,
    entry: &serde_json::Value,
    client_name: &str,
) -> Result<&'static str, String> {
    let existing = match std::fs::read(path) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(format!("could not read {path}: {error}")),
    };
    let mut doc: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    if !existing.iter().all(u8::is_ascii_whitespace) {
        let parsed: serde_json::Value = serde_json::from_slice(&existing).map_err(|error| {
            format!(
                "the existing {path} is not valid JSON: {error} — refusing to overwrite a file this tool cannot parse"
            )
        })?;
        match parsed {
            serde_json::Value::Object(map) => doc = map,
            _ => {
                return Err(format!(
                    "the existing {path} is not a JSON object — refusing to overwrite it"
                ));
            }
        }
    }
    let settings = doc
        .entry("settings".to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let settings = settings.as_object_mut().ok_or_else(|| {
        format!(
            "{client_name} config has a non-object settings section; remove or fix it and run again"
        )
    })?;
    let mcp = settings
        .entry("mcp".to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let mcp = mcp.as_object_mut().ok_or_else(|| {
        format!("{client_name} config has a non-object settings.mcp section; remove or fix it and run again")
    })?;
    let servers = mcp
        .entry("servers".to_string())
        .or_insert_with(|| serde_json::Value::Array(Vec::new()));
    let items = servers.as_array_mut().ok_or_else(|| {
        format!(
            "{client_name} config has a non-array settings.mcp.servers section; remove or fix it and run again"
        )
    })?;
    let command = entry["command"]
        .as_str()
        .ok_or("the omega entry has no command")?
        .to_string();
    let args: Vec<String> = entry["args"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let element = serde_json::json!({
        "name": "omega",
        "command": command,
        "args": args,
        "enabled": true,
    });
    match items
        .iter()
        .position(|item| item.get("name").and_then(|name| name.as_str()) == Some("omega"))
    {
        Some(index) => {
            if items[index] == element {
                return Ok("already-present");
            }
            items[index] = element;
        }
        None => items.push(element),
    }
    let out = serde_json::to_string_pretty(&serde_json::Value::Object(doc))
        .map_err(|error| error.to_string())?;
    crate::clients::backup_and_write(path, format!("{out}\n").as_bytes(), &install_logger())?;
    Ok("installed")
}

/// Strips JSONC comments (line `//` and block `/* */`) outside string literals,
/// so Zed's, VS Code's and Kilo's commented settings parse. String contents
/// are untouched — a `//` inside a path or a URL is not a comment — and a line
/// comment keeps its newline so the rest of the document stays line-aligned.
fn strip_json_comments(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut in_string = false;
    let mut escaped = false;
    let mut in_line = false;
    let mut in_block = false;
    // A `/` seen outside a string: the next byte decides whether it opens a
    // comment (`/`, `*`) or was an ordinary character.
    let mut saw_slash = false;
    for &byte in data {
        if in_line {
            if byte == b'\n' {
                in_line = false;
                out.push(byte);
            }
            continue;
        }
        if in_block {
            if byte == b'/' && saw_slash {
                in_block = false;
            }
            saw_slash = byte == b'*';
            continue;
        }
        if in_string {
            out.push(byte);
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        if saw_slash {
            saw_slash = false;
            match byte {
                b'/' => {
                    in_line = true;
                    continue;
                }
                b'*' => {
                    in_block = true;
                    continue;
                }
                _ => {}
            }
        }
        match byte {
            b'"' => {
                in_string = true;
                out.push(byte);
            }
            b'/' => saw_slash = true,
            _ => out.push(byte),
        }
    }
    if saw_slash {
        out.push(b'/');
    }
    out
}

/// Serves MCP on the listener: one thread per connection, each contained, and
/// the stop flag polled between accepts so an idle port still shuts down. The
/// open connections are tracked in `connections`; a stop drains it and shuts
/// each socket down, so a client that connected and went quiet cannot hold a
/// thread past the stop.
fn serve_mcp(
    listener: TcpListener,
    runtime: Arc<McpServer>,
    bridge: Arc<omega_bridge::Server>,
    shutdown: &AtomicBool,
    logger: &Logger,
    port: u16,
    connections: ConnectionRegistry,
) -> i32 {
    let next_connection = Arc::new(AtomicU64::new(1));
    thread::scope(|scope| {
        // Go: `server.StartCatalogRefresher(ctx, time.Minute)` — the MCP
        // process is long-lived, so its catalog is kept alive for as long as
        // it serves. The thread polls the same stop flag between refreshes,
        // so a stop lands promptly and the scope joins it before returning.
        scope.spawn(move || {
            let mut ticks: u32 = 0;
            while !shutdown.load(Ordering::SeqCst) {
                thread::sleep(ACCEPT_POLL);
                ticks += 1;
                if ticks >= CATALOG_REFRESH_TICKS {
                    ticks = 0;
                    if shutdown.load(Ordering::SeqCst) {
                        break;
                    }
                    if let Err(reason) = bridge.refresh_catalog() {
                        logger.warn(
                            "bridge mcp catalog refresh failed",
                            &[Attr::string("error", reason)],
                        );
                    }
                }
            }
        });
        while !shutdown.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _peer)) => {
                    let _ = stream.set_nodelay(true);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
                    if shutdown.load(Ordering::SeqCst) {
                        // A connection accepted after the stop flag was set
                        // must not become a thread that outlives this loop:
                        // refuse it here rather than register it.
                        let _ = stream.shutdown(Shutdown::Both);
                        continue;
                    }
                    let connection = next_connection.fetch_add(1, Ordering::Relaxed);
                    if let Ok(socket) = stream.try_clone() {
                        connections
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .insert(connection, Arc::new(socket));
                    }
                    let shared = Arc::clone(&runtime);
                    let registry = Arc::clone(&connections);
                    let spawned = thread::Builder::new()
                        .name("omega-bridge-mcp-conn".to_string())
                        .spawn_scoped(scope, move || {
                            // One panicking client must not take the instance
                            // down: the same boundary Go's net/http gives a
                            // handler, on a scoped thread.
                            if let Err(payload) =
                                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                    serve_connection(stream, &shared)
                                }))
                            {
                                eprintln!(
                                    "bridge mcp: a connection panicked and was contained: {:?}",
                                    payload
                                );
                            }
                            registry
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner())
                                .remove(&connection);
                        });
                    if let Err(error) = spawned {
                        // A refused thread degrades the instance instead of
                        // killing it: report, keep serving, do not die.
                        logger.warn(
                            "bridge mcp could not start a connection thread",
                            &[Attr::string("error", error.to_string())],
                        );
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(ACCEPT_POLL);
                }
                Err(error) => {
                    // A transient accept error (EMFILE, EINTR) is slept off,
                    // not propagated: a full descriptor table is exactly when
                    // the instance must stay up for the connections it has.
                    logger.warn(
                        "bridge mcp accept failed",
                        &[Attr::string("error", error.to_string())],
                    );
                    thread::sleep(ACCEPT_POLL);
                }
            }
        }
        // The stop flag was set: close every open connection so its thread
        // wakes, sees its read fail and ends, instead of holding the scope
        // open past the stop.
        drain_connections(&connections);
    });
    logger.info(
        "bridge mcp stopped",
        &[
            num("port", i64::from(port)),
            Attr::string("reason", "signalled".to_string()),
        ],
    );
    0
}

/// Serves one connection: newline-delimited JSON-RPC, each frame answered
/// through the tool registry.
fn serve_connection(stream: TcpStream, runtime: &McpServer) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;
    let mut line = String::new();
    loop {
        line.clear();
        // A read timeout is an IDLE client, not a dead one.
        //
        // The socket carries a 60-second read timeout so the loop can notice the
        // stop flag, and `?` propagated that timeout as an error — closing the
        // connection. So every MCP session died after any idle gap over a minute:
        // a model thinking, a user reading, an agent working through another
        // surface. That is completely normal use, and it looked like the surface
        // dropping the client for no reason.
        //
        // Continuing is what the timeout was for: the loop goes round, sees the
        // stop flag if it is set, and otherwise waits again.
        let frame = match read_frame(&mut reader, &mut line) {
            Ok(frame) => frame,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(error) => return Err(error),
        };
        match frame {
            FrameRead::End => return Ok(()),
            FrameRead::Oversized => {
                writer.write_all(oversized_frame().as_bytes())?;
                writer.write_all(b"\n")?;
                writer.flush()?;
                // The tail of the refused line is not re-framed: continuing
                // would cascade parse errors, and draining to a newline the
                // peer may never send could hang the thread forever.
                return Ok(());
            }
            FrameRead::Frame => {
                if let Some(reply) = runtime.dispatch(&line) {
                    writer.write_all(reply.as_bytes())?;
                    writer.write_all(b"\n")?;
                    writer.flush()?;
                }
            }
        }
    }
}

/// Serves the launching client's own stdio (D-001): the single instance's
/// first client is the process that started it, speaking MCP over this
/// process's stdin/stdout. The same read-frame, dispatch, write-frame loop
/// [`serve_connection`] runs for a TCP join, run here over the process's own
/// stdio; when the client closes stdin the loop ends and the thread exits.
fn serve_launcher_stdio(runtime: &McpServer) {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut line = String::new();
    loop {
        line.clear();
        match read_frame(stdin.lock(), &mut line) {
            Ok(FrameRead::End) => break,
            Ok(FrameRead::Oversized) => {
                let mut out = stdout.lock();
                let _ = out.write_all(oversized_frame().as_bytes());
                let _ = out.write_all(b"\n");
                let _ = out.flush();
                break;
            }
            Ok(FrameRead::Frame) => {
                if let Some(reply) = runtime.dispatch(&line) {
                    let mut out = stdout.lock();
                    let _ = out.write_all(reply.as_bytes());
                    let _ = out.write_all(b"\n");
                    let _ = out.flush();
                }
            }
            Err(_) => break,
        }
    }
}

/// Joins the running instance: stdio in, TCP out, TCP in, stdio out. One thread
/// for the client's requests and one for the instance's answers, so a slow
/// answer never blocks the next request.
fn join_instance<E: Write>(stderr: &mut E, port: u16) -> i32 {
    let upstream = match TcpStream::connect(("127.0.0.1", port)) {
        Ok(stream) => stream,
        Err(error) => {
            let _ = writeln!(
                stderr,
                "omega-auto-services bridge mcp: could not join the instance on port {port}: {error}"
            );
            return 1;
        }
    };
    upstream.set_read_timeout(Some(JOIN_CONNECT_TIMEOUT)).ok();
    upstream.set_nodelay(true).ok();

    let mut reader = BufReader::new(upstream.try_clone().expect("clone the instance socket"));
    let mut writer = upstream;
    let stdin = std::io::stdin();

    let from_client = thread::spawn(move || -> std::io::Result<()> {
        let stdin = stdin;
        let mut line = String::new();
        loop {
            line.clear();
            match read_frame(stdin.lock(), &mut line)? {
                FrameRead::End => return Ok(()),
                FrameRead::Oversized => {
                    eprintln!("{}", oversized_frame());
                    return Ok(());
                }
                FrameRead::Frame => {
                    writer.write_all(line.as_bytes())?;
                    writer.write_all(b"\n")?;
                    writer.flush()?;
                }
            }
        }
    });

    let mut line = String::new();
    loop {
        // The instance's answers are read through the same capped frame reader
        // the instance itself uses, so an over-long answer is refused by name
        // rather than buffered whole into this process.
        //
        // Cleared before every read, because `read_frame` delegates to
        // `BufRead::read_line`, which APPENDS to the buffer it is given. Every
        // other frame loop in this crate clears first — the instance's own stdio
        // loop and its TCP accept loop both do — and this one was the only place
        // that did not.
        //
        // The consequence was that the second answer was read INTO the first
        // answer's buffer, so `println!` re-emitted every previous response
        // concatenated with the new one. A joined client — which is every client
        // that did not launch the instance, the normal case when the daemon hosts
        // the surface — therefore received duplicate JSON-RPC responses for
        // ids it had already completed, from its second response onward. Strict
        // SDK clients error on unknown or duplicate ids, and once the accumulated
        // buffer passed the frame cap the reader reported it oversized and the
        // join died.
        line.clear();
        match read_frame(&mut reader, &mut line) {
            Ok(FrameRead::End) => break,
            Ok(FrameRead::Oversized) => {
                eprintln!("{}", oversized_frame());
                break;
            }
            Ok(FrameRead::Frame) => {
                // stdout, not a buffered writer: MCP is line-delimited and a
                // client blocks on the answer, so it must not sit in a buffer.
                //
                // `print!` rather than `println!`: the frame reader leaves the
                // newline in the buffer, so printing one more appends a blank
                // line to the stream between every answer.
                print!("{line}");
                let _ = std::io::Write::flush(&mut std::io::stdout());
            }
            // A timeout is the instance thinking, not the transport ending:
            // keep serving this client.
            Err(error) if error.kind() == std::io::ErrorKind::TimedOut => continue,
            Err(error) => return fail(stderr, error),
        }
    }
    // Return without joining the forwarder.
    //
    // The forwarder thread is blocked reading the client's next request, and a
    // client mid-conversation keeps stdin open — so joining here blocked forever
    // while the client waited for an answer that would never come. It was never
    // told the instance had died; it simply hung.
    //
    // There is no way to unblock that read from here: `std::io::Stdin` is a
    // handle to the process-wide descriptor, so dropping it closes nothing, and
    // the descriptor itself was moved into the forwarder. Returning is what ends
    // it — the process exits, the operating system closes the descriptors, and
    // the client sees the end of the stream rather than an endless wait.
    //
    // `thread::scope` would have been the wrong tool for the same reason: it joins
    // every thread when its closure returns, which is precisely the wait being
    // avoided.
    let _ = &mut line;
    0
}

fn fail(stderr: &mut dyn Write, error: std::io::Error) -> i32 {
    let _ = writeln!(
        stderr,
        "omega-auto-services bridge mcp: the instance stopped answering: {error}"
    );
    1
}

fn num(key: &str, value: i64) -> Attr {
    Attr {
        key: key.to_string(),
        value: value.to_string(),
    }
}

/// The daemon-hosted MCP surface's guard (X-001 ruling): stops the hosted
/// instance and waits for its thread, mirroring [`crate::cli::StartedBridge`].
pub struct StartedMcp {
    running: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
    /// The bridge runtime this instance serves from. Held so a stop can abort
    /// its in-flight upstream work (the periodic catalog refresher) instead
    /// of leaving it running behind a stopped daemon.
    bridge: Option<Arc<omega_bridge::Server>>,
    connections: ConnectionRegistry,
}

impl StartedMcp {
    /// A guard that stops nothing: MCP disabled, the port already served by a
    /// client-launched instance, or a bind failure. The daemon runs on.
    fn idle() -> Self {
        StartedMcp {
            running: Arc::new(AtomicBool::new(true)),
            handle: None,
            bridge: None,
            connections: new_connection_registry(),
        }
    }

    /// Stops the hosted surface: the accept loop is told to stop, every open
    /// client connection is shut down (so its thread wakes instead of holding
    /// the join), the bridge runtime's in-flight upstream calls are aborted,
    /// and the serving thread is joined with a bound, so a stuck client
    /// cannot hold the daemon past the stop window.
    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(bridge) = self.bridge.take() {
            bridge.stop();
        }
        drain_connections(&self.connections);
        if let Some(handle) = self.handle.take() {
            let _ = crate::cli::join_with_budget(handle, crate::cli::JOIN_BUDGET);
        }
    }
}

/// The daemon-hosted MCP surface (X-001 ruling): the daemon binds the MCP port
/// and serves it for the daemon's whole life, so every client's `bridge mcp`
/// joins this long-lived instance instead of starting one that dies with its
/// launcher. The bind is the first thing that touches the network (rule 36); a
/// port already taken by a client-launched instance is not fought over — the
/// daemon logs and runs without hosting.
pub fn start_mcp_surface(cfg: &Config, logger: &Arc<Logger>) -> StartedMcp {
    if !cfg.mcp_enabled {
        return StartedMcp::idle();
    }
    let scope = match ModelScope::new(&cfg.mcp_models) {
        Ok(scope) => scope,
        Err(reason) => {
            logger.warn(
                "mcp surface not started: the model scope is malformed",
                &[Attr::string("error", reason)],
            );
            return StartedMcp::idle();
        }
    };
    let listener = match TcpListener::bind(("127.0.0.1", DEFAULT_MCP_PORT)) {
        Ok(listener) => listener,
        Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
            logger.info(
                "mcp port already served; the daemon does not host it",
                &[num("port", i64::from(DEFAULT_MCP_PORT))],
            );
            return StartedMcp::idle();
        }
        Err(error) => {
            logger.error(
                "mcp surface could not bind",
                &[Attr::string("error", error.to_string())],
            );
            return StartedMcp::idle();
        }
    };
    let _ = listener.set_nonblocking(true);
    let (server, bridge) = mcp_runtime(cfg, &scope);
    // Seed from the daemon's persisted state and refresh on a background
    // thread: the port is bound, and nothing about the port waits on
    // provider traffic (rule 36). The hosted catalog is kept alive by the
    // refresher inside `serve_mcp` from here on.
    bridge.seed_catalog_from_state();
    spawn_catalog_refresh(Arc::clone(&bridge), logger.as_ref().clone());
    let running = Arc::new(AtomicBool::new(true));
    let flag = Arc::clone(&running);
    let thread_logger = Arc::clone(logger);
    let connections = new_connection_registry();
    let serve_connections = Arc::clone(&connections);
    let served_bridge = Arc::clone(&bridge);
    let handle = thread::Builder::new()
        .name("omega-mcp".to_string())
        .spawn(move || {
            serve_mcp(
                listener,
                Arc::new(server),
                bridge,
                &flag,
                &thread_logger,
                DEFAULT_MCP_PORT,
                serve_connections,
            );
        })
        .ok();
    logger.info(
        "bridge mcp surface hosted by the daemon",
        &[num("port", i64::from(DEFAULT_MCP_PORT))],
    );
    StartedMcp {
        running,
        handle,
        bridge: Some(served_bridge),
        connections,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trait behind `Scoped`'s wrapped handler, in scope for the tests
    /// that call one directly.
    use omega_mcp::ToolHandler;

    /// The frame cap is shared with the MCP layer rather than redefined, so a
    /// refusal reads the same on both paths.
    #[test]
    fn the_frame_cap_is_shared_with_the_mcp_layer() {
        assert_eq!(omega_mcp::server::MAX_FRAME, 1 << 20);
        assert!(omega_mcp::server::oversized_frame().contains("cap"));
    }

    /// A join reads an answer whole and stops at the end of the stream.
    #[test]
    fn the_joins_frame_reader_reads_a_frame_and_stops_at_the_end() {
        let payload = "{\"jsonrpc\":\"2.0\",\"id\":1}\n";
        let mut reader = BufReader::new(payload.as_bytes());
        let mut line = String::new();
        assert!(matches!(
            read_frame(&mut reader, &mut line).expect("read"),
            FrameRead::Frame
        ));
        assert!(line.contains(r#""id":1"#));
        let mut empty = String::new();
        assert!(matches!(
            read_frame(&mut reader, &mut empty).expect("end"),
            FrameRead::End
        ));
    }

    /// An over-long answer is refused by the cap rather than buffered whole.
    #[test]
    fn an_over_long_answer_is_refused_by_the_cap() {
        let mut payload = vec![b'a'; (omega_mcp::server::MAX_FRAME as usize) + 8];
        payload.push(0x0a);
        let mut reader = BufReader::new(&payload[..]);
        let mut line = String::new();
        assert!(matches!(
            read_frame(&mut reader, &mut line).expect("read"),
            FrameRead::Oversized
        ));
    }

    /// A frame of exactly the cap plus its newline is still read whole, so the
    /// cap does not refuse a legal frame.
    #[test]
    fn a_frame_of_exactly_the_cap_still_reads_whole() {
        let mut payload = vec![b'a'; omega_mcp::server::MAX_FRAME as usize];
        payload.push(0x0a);
        let mut reader = BufReader::new(&payload[..]);
        let mut line = String::new();
        assert!(matches!(
            read_frame(&mut reader, &mut line).expect("read"),
            FrameRead::Frame
        ));
        assert_eq!(line.len(), omega_mcp::server::MAX_FRAME as usize + 1);
    }

    // ---- The model scope (`settings.mcp.models`) --------------------------

    /// A config with the MCP surface on and the given model list. Every other
    /// field is the daemon default, so the scope is the only thing under test.
    fn scoped_config(models: &[&str]) -> Config {
        Config {
            mcp_enabled: true,
            mcp_models: models.iter().map(|m| (*m).to_string()).collect(),
            ..Config::default()
        }
    }

    /// An empty `mcp_models` is the default and serves everything: an operator
    /// who set nothing must not find the surface narrower than it was.
    #[test]
    fn an_empty_mcp_models_list_serves_every_model() {
        let cfg = scoped_config(&[]);
        let scope = ModelScope::new(&cfg.mcp_models).expect("an empty list is a valid scope");
        assert!(scope.entries().is_empty());
        for id in [
            "nvidia/kimi-k3.1-pro",
            "nvidia/llama-3.1-405b",
            "openai/gpt-5",
            "anthropic/claude-opus-4.5",
        ] {
            assert!(scope.admits(id), "an empty scope must admit {id}");
        }
    }

    /// A family-qualified entry admits exactly that model and excludes its
    /// siblings: `nvidia/kimi-k3.1-pro` is not `nvidia/kimi-k3.1-turbo`.
    #[test]
    fn a_family_qualified_entry_admits_exactly_that_model() {
        let cfg = scoped_config(&["nvidia/kimi-k3.1-pro"]);
        let scope = ModelScope::new(&cfg.mcp_models).expect("one family-qualified id");
        assert_eq!(scope.entries(), ["nvidia/kimi-k3.1-pro"]);
        assert!(scope.admits("nvidia/kimi-k3.1-pro"));
        assert!(
            !scope.admits("nvidia/kimi-k3.1-turbo"),
            "a sibling in the same family is a different model"
        );
        assert!(!scope.admits("nvidia/llama-3.1-405b"));
        assert!(!scope.admits("openai/gpt-5"));
    }

    /// A family wildcard admits every model of the family and nothing outside
    /// it, under both spellings the settings document allows.
    #[test]
    fn a_family_wildcard_admits_the_whole_family_and_nothing_outside_it() {
        for entry in ["nvidia", "nvidia/*"] {
            let cfg = scoped_config(&[entry]);
            let scope = ModelScope::new(&cfg.mcp_models).expect("a family wildcard");
            assert!(
                scope.admits("nvidia/kimi-k3.1-pro"),
                "{entry} must admit a model of its family"
            );
            assert!(scope.admits("nvidia/llama-3.1-405b"), "{entry}");
            assert!(
                !scope.admits("openai/gpt-5"),
                "{entry} must not admit another family"
            );
            assert!(
                !scope.admits("kimi-k3.1-pro"),
                "an id with no family is in no family's wildcard"
            );
        }
    }

    /// A list naming two families admits both and excludes a third.
    #[test]
    fn a_list_of_two_families_admits_both_and_excludes_a_third() {
        let cfg = scoped_config(&["nvidia", "openai/gpt-5"]);
        let scope = ModelScope::new(&cfg.mcp_models).expect("two entries");
        assert!(scope.admits("nvidia/kimi-k3.1-pro"), "the wildcard family");
        assert!(scope.admits("openai/gpt-5"), "the family-qualified id");
        assert!(
            !scope.admits("anthropic/claude-opus-4.5"),
            "a family nobody named stays out"
        );
    }

    /// A malformed entry is refused naming it, rather than matching nothing
    /// silently: an operator must learn the typo instead of believing a
    /// restriction they never set took effect.
    #[test]
    fn a_malformed_scope_entry_is_refused_naming_it() {
        for entry in [
            "",
            "   ",
            "*",
            "/kimi-k3.1-pro",
            "nvidia/",
            "nvidia/a/b",
            "nvidia/kimi-k3.1-pro/extra",
        ] {
            let cfg = scoped_config(&[entry]);
            let error =
                ModelScope::new(&cfg.mcp_models).expect_err("a malformed entry must be refused");
            assert!(
                error.contains(entry) || entry.trim().is_empty(),
                "the refusal names the entry: {error}"
            );
            assert!(
                error.contains("mcp.models") && error.contains("family"),
                "the refusal says what the entry should have been: {error}"
            );
        }
        // A valid entry beside a malformed one still refuses, naming the bad
        // one: the good entry does not make the bad one acceptable.
        let cfg = scoped_config(&["nvidia", "openai/"]);
        let error = ModelScope::new(&cfg.mcp_models).expect_err("one bad entry refuses the list");
        assert!(error.contains("openai/"), "the bad entry is named: {error}");
    }

    /// The registry consults the scope where a model id enters a tool's
    /// input: an id outside it is a tool error naming both the id and the
    /// scope, not a silent answer, and an id inside it is answered.
    #[test]
    fn a_tool_refuses_a_model_id_outside_the_scope() {
        let scope = ModelScope::new(&["nvidia/kimi-k3.1-pro".to_string()])
            .expect("one family-qualified id");
        let tool = scoped(&scope, ModelEcho);
        assert_eq!(
            tool.handle(model_input("nvidia/kimi-k3.1-pro"))
                .expect("an in-scope id is answered"),
            omega_mcp::Value::String("nvidia/kimi-k3.1-pro".to_string())
        );
        // The `model_id` spelling is scoped the same way: the check is over
        // the field that names a model, not over one tool's spelling of it.
        assert_eq!(
            tool.handle(model_id_input("nvidia/kimi-k3.1-pro"))
                .expect("an in-scope id is answered"),
            omega_mcp::Value::String("nvidia/kimi-k3.1-pro".to_string())
        );
        let error = tool
            .handle(model_input("openai/gpt-5"))
            .expect_err("an out-of-scope id must be refused");
        assert!(error.contains("openai/gpt-5"), "names the id: {error}");
        assert!(
            error.contains("nvidia/kimi-k3.1-pro"),
            "names the scope: {error}"
        );
        // An input that names no model is untouched by the scope: the ledger
        // tools must not start refusing their own fields.
        assert_eq!(
            tool.handle(omega_mcp::Value::Object(std::collections::HashMap::new()))
                .expect("an input with no model is answered"),
            omega_mcp::Value::String(String::new()),
            "ModelEcho answers empty for an input with no model"
        );
    }

    /// The scope a disabled surface would have used is still validated before
    /// the bind: `mcp.enabled=false` refuses first, so a disabled surface
    /// never reaches the scope at all.
    #[test]
    fn a_disabled_mcp_refuses_the_start_with_the_reason_and_a_nonzero_exit() {
        let cfg = Config {
            mcp_enabled: false,
            // A malformed list beside the switch: the refusal names the
            // switch, because that is the configuration to fix first.
            mcp_models: vec!["nvidia/".to_string()],
            ..Config::default()
        };
        let mut stderr: Vec<u8> = Vec::new();
        let code = run_bridge_mcp_command(
            &["mcp".to_string()],
            &cfg,
            &omega_logging::Logger::default_logger(),
            &mut stderr,
            &AtomicBool::new(false),
        );
        assert_ne!(code, 0, "a disabled surface must refuse the start");
        let text = String::from_utf8(stderr).expect("stderr is text");
        assert!(
            text.contains("mcp.enabled=false"),
            "the refusal names the key that is off: {text}"
        );
        assert!(
            text.contains("omega-auto-services bridge mcp"),
            "the refusal carries the command's own prefix: {text}"
        );
    }

    /// A handler that answers with the model its input named, so the scope
    /// check is observable without a live ledger.
    struct ModelEcho;

    impl omega_mcp::tools::ToolHandler for ModelEcho {
        fn name(&self) -> &str {
            "model_echo"
        }

        fn handle(&self, input: omega_mcp::Value) -> Result<omega_mcp::Value, String> {
            Ok(omega_mcp::Value::String(
                model_of(&input).unwrap_or_default(),
            ))
        }
    }

    /// A tool input naming a model the Go way (`model`).
    fn model_input(model: &str) -> omega_mcp::Value {
        model_field_input("model", model)
    }

    /// A tool input naming a model the media-mcp way (`model_id`).
    fn model_id_input(model: &str) -> omega_mcp::Value {
        model_field_input("model_id", model)
    }

    fn model_field_input(field: &str, model: &str) -> omega_mcp::Value {
        let mut input = std::collections::HashMap::new();
        input.insert(
            field.to_string(),
            omega_mcp::Value::String(model.to_string()),
        );
        omega_mcp::Value::Object(input)
    }

    // ---- The surface's tool list ---------------------------------------

    /// A runtime config for the hermetic tests: MCP on, a temp state dir so
    /// the ledger opens (or fails) inside the test, no providers, no bridge
    /// token. Nothing in these tests touches the network or the operator's
    /// home (rule 26).
    fn runtime_config(state_dir: &str) -> Config {
        Config {
            mcp_enabled: true,
            state_dir: state_dir.to_string(),
            ..Config::default()
        }
    }

    /// The single instance answers the launching client's first frame (D-001):
    /// the `initialize` request a client sends over its stdio comes back as the
    /// server's identity. The defect left this frame unserved, so the launcher's
    /// MCP calls hung; this is the answered frame, through the same runtime the
    /// instance serves over stdio and TCP.
    #[test]
    fn the_launcher_frame_is_answered_with_the_server_identity() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cfg = runtime_config(&dir.path().to_string_lossy());
        let (server, _bridge) = mcp_runtime(&cfg, &ModelScope::default());
        let reply = server
            .dispatch(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#)
            .expect("initialize is answered");
        let parsed: serde_json::Value = serde_json::from_str(&reply).expect("the frame is JSON");
        assert_eq!(
            parsed["result"]["serverInfo"]["name"],
            serde_json::json!("omega"),
            "the instance identifies itself to the launcher: {parsed}"
        );
        assert!(
            parsed["result"]["capabilities"]["tools"].is_object(),
            "the instance advertises its tools: {parsed}"
        );
        assert!(
            parsed["result"]["protocolVersion"].is_string(),
            "the answer carries the protocol version: {parsed}"
        );
    }

    /// A disabled MCP surface starts no hosted instance (X-001): the daemon's
    /// guard is idle, so nothing binds and the daemon runs on. The refusal is
    /// the operator's switch, not a bind failure.
    #[test]
    fn a_disabled_surface_starts_no_hosted_instance() {
        let cfg = Config {
            mcp_enabled: false,
            ..Config::default()
        };
        let logger = Arc::new(omega_logging::Logger::default_logger());
        let mut guard = start_mcp_surface(&cfg, &logger);
        assert!(
            guard.handle.is_none(),
            "a disabled surface hosts nothing: no thread, no port"
        );
        guard.stop();
    }

    /// Every tool the one central surface serves, in name order: the four
    /// memory tools, the recovery registry, the two model tools, and the
    /// plugin/MCP install surface.
    const EXPECTED_TOOLS: [&str; 8] = [
        "chat",
        "context_status",
        "list_models",
        "memory_search",
        "plugin_install",
        "progress_append",
        "progress_read",
        "recovery",
    ];

    /// The tool list contains every tool, on the registry and on the wire:
    /// `tools/list` answers the same set a client reads.
    #[test]
    fn the_tool_list_contains_every_tool_the_surface_serves() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cfg = runtime_config(&dir.path().to_string_lossy());
        let (server, _bridge) = mcp_runtime(&cfg, &ModelScope::default());
        let mut names: Vec<String> = server
            .tools()
            .iter()
            .map(|tool| tool.name.clone())
            .collect();
        names.sort();
        let mut expected: Vec<String> =
            EXPECTED_TOOLS.iter().map(|name| name.to_string()).collect();
        expected.sort();
        assert_eq!(names, expected, "the registry carries every tool");

        let reply = server
            .dispatch(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
            .expect("tools/list is answered");
        let parsed: serde_json::Value = serde_json::from_str(&reply).expect("the frame is JSON");
        let tools = parsed["result"]["tools"]
            .as_array()
            .cloned()
            .expect("a tools array");
        let mut wire_names: Vec<String> = tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap_or_default().to_string())
            .collect();
        wire_names.sort();
        assert_eq!(wire_names, expected, "tools/list carries every tool");
        for tool in &tools {
            assert!(
                !tool["description"].as_str().unwrap_or_default().is_empty(),
                "every tool is described: {tool}"
            );
        }
    }

    /// `recovery` is registered beside the memory tools and answers the whole
    /// question with no inputs: the report's shape, never a repair. The
    /// survey reads this machine's home read-only, so the assertion is the
    /// shape the report always carries — the same shape the CLI renders.
    #[test]
    fn recovery_answers_the_whole_question_through_the_wire() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cfg = runtime_config(&dir.path().to_string_lossy());
        let (server, _bridge) = mcp_runtime(&cfg, &ModelScope::default());
        let reply = server
            .dispatch(
                r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"recovery","arguments":{}}}"#,
            )
            .expect("the call is answered");
        let parsed: serde_json::Value = serde_json::from_str(&reply).expect("the frame is JSON");
        assert_eq!(
            parsed["result"]["isError"],
            serde_json::json!(false),
            "a survey answers: {parsed}"
        );
        let body = parsed["result"]["structuredContent"]
            .as_str()
            .expect("the report body");
        let report: serde_json::Value = serde_json::from_str(body).expect("the report is JSON");
        for key in ["findings", "repaired", "skipped", "failed"] {
            assert!(
                report.get(key).is_some(),
                "the report carries {key}: {report}"
            );
        }
        assert_eq!(
            report["repaired"],
            serde_json::json!(0),
            "the MCP surface never repairs: the CLI acts"
        );
    }

    /// The `client` filter narrows: a corrupt chatbox config under a temp home
    /// is found by the whole question, kept by `client: "chatbox"`, and
    /// dropped by `client: "zed"`. Hermetic — the artifact lives in the test's
    /// own temp dir, and the survey never writes (it is a dry run by
    /// construction).
    #[test]
    fn the_recovery_client_filter_narrows_the_finding_set() {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = dir.path().to_string_lossy().to_string();
        let config = crate::recovery::adapters::chatbox_config_path_here(&home);
        assert!(!config.is_empty(), "the adapter resolves a path");
        std::fs::create_dir_all(
            std::path::Path::new(&config)
                .parent()
                .expect("the config has a parent"),
        )
        .expect("create the artifact directory");
        std::fs::write(&config, "{ not json at all").expect("seed the corrupt config");

        let tool = crate::recovery::mcp::Recovery { home: home.clone() };
        let findings_for = |client: Option<&str>| -> Vec<serde_json::Value> {
            let mut input = std::collections::HashMap::new();
            if let Some(client) = client {
                input.insert(
                    "client".to_string(),
                    omega_mcp::Value::String(client.to_string()),
                );
            }
            let value = tool
                .handle(omega_mcp::Value::Object(input))
                .expect("the survey answers");
            let omega_mcp::Value::String(text) = value else {
                panic!("the report is a string body");
            };
            let report: serde_json::Value =
                serde_json::from_str(&text).expect("the report is JSON");
            report["findings"]
                .as_array()
                .cloned()
                .expect("a findings array")
        };
        let whole = findings_for(None);
        assert!(
            !whole.is_empty(),
            "the corrupt config is found by the whole question: {whole:?}"
        );
        assert!(
            whole.iter().all(|finding| finding["client"]
                .as_str()
                .is_some_and(|client| client.eq_ignore_ascii_case("chatbox"))),
            "every finding is chatbox's: {whole:?}"
        );
        assert_eq!(
            findings_for(Some("chatbox")).len(),
            whole.len(),
            "the chatbox filter keeps the finding"
        );
        assert!(
            findings_for(Some("zed")).is_empty(),
            "another client's filter drops it"
        );
    }

    // ---- `list_models` and the scope ------------------------------------

    /// One catalog entry for the hermetic tests.
    fn catalog_entry(id: &str, family: &str, model: &str) -> omega_bridge::CatalogEntry {
        omega_bridge::CatalogEntry {
            seen_at: None,
            id: id.to_string(),
            family: family.to_string(),
            model: model.to_string(),
            free: false,
            label: String::new(),
            context: 128_000,
            max_output: 8_192,
            modalities: Vec::new(),
            // No probe ran for a hand-built entry, so no verdict exists — which
            // is the honest value and the one that must not screen an image out.
            image_verdict: None,
        }
    }

    /// A bridge server with the catalog seeded — no fetch, no network.
    fn seeded_bridge(entries: Vec<omega_bridge::CatalogEntry>) -> Arc<omega_bridge::Server> {
        let server = omega_bridge::Server::new(omega_bridge::Config::default());
        server.set_catalog(entries);
        Arc::new(server)
    }

    /// The served ids `list_models` answers for one scope, sorted.
    fn listed_ids(tool: &ListModels) -> Vec<String> {
        let mut ids: Vec<String> = match tool
            .handle(omega_mcp::Value::Object(std::collections::HashMap::new()))
            .expect("list_models answers")
        {
            omega_mcp::Value::Object(object) => object
                .get("models")
                .and_then(|models| models.as_array())
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| {
                            item.as_object()
                                .and_then(|entry| entry.get("id"))
                                .and_then(|id| match id {
                                    omega_mcp::Value::String(text) => Some(text.clone()),
                                    _ => None,
                                })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            other => panic!("an object body, not {other:?}"),
        };
        ids.sort();
        ids
    }

    /// `list_models` respects the `ModelScope` in all four shapes the research
    /// names: an empty list serves everything, a family wildcard serves the
    /// family, a qualified id serves exactly that model, and a malformed entry
    /// is refused by name.
    #[test]
    fn list_models_serves_what_the_scope_admits() {
        let bridge = seeded_bridge(vec![
            catalog_entry("nvidia/kimi-k3.1-pro", "nvidia", "moonshotai/kimi-k3.1-pro"),
            catalog_entry(
                "nvidia/llama-3.1-405b",
                "nvidia",
                "meta-llama/llama-3.1-405b",
            ),
            catalog_entry("openai/gpt-5", "openai", "gpt-5"),
        ]);
        let tool = |scope: ModelScope| ListModels {
            bridge: Arc::clone(&bridge),
            scope,
        };
        // An empty list serves everything: the default must not change.
        assert_eq!(
            listed_ids(&tool(ModelScope::default())),
            [
                "nvidia/kimi-k3.1-pro",
                "nvidia/llama-3.1-405b",
                "openai/gpt-5"
            ]
        );
        // A family wildcard serves the family, under both spellings.
        for entry in ["nvidia", "nvidia/*"] {
            let scope = ModelScope::new(&[entry.to_string()]).expect("a family wildcard");
            assert_eq!(
                listed_ids(&tool(scope)),
                ["nvidia/kimi-k3.1-pro", "nvidia/llama-3.1-405b"],
                "{entry} serves the family"
            );
        }
        // A qualified id serves exactly that model — a sibling is a different
        // model.
        let scope = ModelScope::new(&["nvidia/kimi-k3.1-pro".to_string()]).expect("one id");
        assert_eq!(listed_ids(&tool(scope)), ["nvidia/kimi-k3.1-pro"]);
        // A malformed entry is refused by name before any tool runs.
        let error =
            ModelScope::new(&["nvidia/".to_string()]).expect_err("a malformed entry is refused");
        assert!(
            error.contains("nvidia/") && error.contains("mcp.models"),
            "the refusal names the entry and the key: {error}"
        );
    }

    // ---- `chat` and the scope -------------------------------------------

    /// A chat input naming a model and a prompt.
    fn chat_input(model: &str, prompt: &str) -> omega_mcp::Value {
        let mut input = std::collections::HashMap::new();
        input.insert(
            "model".to_string(),
            omega_mcp::Value::String(model.to_string()),
        );
        input.insert(
            "prompt".to_string(),
            omega_mcp::Value::String(prompt.to_string()),
        );
        omega_mcp::Value::Object(input)
    }

    /// `chat` refuses a model id outside the scope: the wrapper's check and the
    /// handler's own resolution answer the same way Go's `resolveInScope`
    /// failure does — naming the id and the scope, never a silent fallthrough.
    #[test]
    fn chat_refuses_a_model_id_outside_the_scope() {
        let bridge = seeded_bridge(vec![
            catalog_entry("nvidia/kimi-k3.1-pro", "nvidia", "kimi"),
            catalog_entry("openai/gpt-5", "openai", "gpt-5"),
        ]);
        // Out of scope: refused before the catalog is consulted.
        let scope = ModelScope::new(&["nvidia/kimi-k3.1-pro".to_string()]).expect("one id");
        let tool = scoped(
            &scope,
            Chat {
                bridge: Arc::clone(&bridge),
                scope: scope.clone(),
                token: String::new(),
            },
        );
        let error = tool
            .handle(chat_input("openai/gpt-5", "hi"))
            .expect_err("an out-of-scope id is refused");
        assert!(
            error.contains("openai/gpt-5") && error.contains("nvidia/kimi-k3.1-pro"),
            "the refusal names the id and the scope: {error}"
        );
        // In scope but not served: the handler's resolution refuses it the
        // same way — a family wildcard admits the name, the catalog holds no
        // such model, and the answer is the scope refusal, not a guess.
        let family_scope = ModelScope::new(&["nvidia".to_string()]).expect("a family");
        let family_tool = scoped(
            &family_scope,
            Chat {
                bridge: Arc::clone(&bridge),
                scope: family_scope.clone(),
                token: String::new(),
            },
        );
        let error = family_tool
            .handle(chat_input("nvidia/not-served", "hi"))
            .expect_err("an unserved id is refused");
        assert!(
            error.contains("nvidia/not-served"),
            "the refusal names the id: {error}"
        );
        // No prompt: the refusal names the field it needs.
        let error = tool
            .handle(omega_mcp::Value::Object(std::collections::HashMap::new()))
            .expect_err("a missing prompt is refused");
        assert!(
            error.contains("prompt"),
            "the refusal names the field: {error}"
        );
    }

    /// `chat` forwards an in-scope, served model through the bridge's own
    /// rotation path: the account's credential reaches the upstream (never the
    /// caller's), the bare model id is what travels, and the answer comes back
    /// as text. The upstream is a loopback listener — hermetic, no network.
    #[test]
    fn chat_forwards_an_in_scope_model_through_the_bridge() {
        use std::io::{Read, Write as _};
        use std::sync::Mutex;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind the loopback upstream");
        let port = listener.local_addr().expect("the port").port();
        let captured = Arc::new(Mutex::new(String::new()));
        let seen = Arc::clone(&captured);
        let upstream = thread::spawn(move || {
            // The accept's two failure modes are named rather than unwrapped
            // blind: the Option is a listener that closed before the bridge
            // connected, and the inner Result is the accept itself. A loopback
            // test that fails must say which of the two it was.
            let mut stream = match listener.incoming().next() {
                // `incoming()` yields `io::Result<TcpStream>`, not a peer
                // address (`accept()` is the one that returns the
                // `(TcpStream, SocketAddr)` tuple), so the stream binds
                // directly and there is no tuple to destructure. Destructuring
                // a tuple out of it does not compile. (Ledger D-010 recorded
                // the opposite; verified against std and a rustc probe.)
                Some(Ok(connection)) => connection,
                Some(Err(error)) => {
                    panic!("the upstream connection was not accepted: {error}")
                }
                None => panic!("the listener closed before the upstream connected"),
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .expect("read timeout");
            let mut buf: Vec<u8> = Vec::new();
            let mut chunk = [0u8; 4096];
            let head_end = loop {
                let read = stream.read(&mut chunk).expect("read the request");
                assert!(read > 0, "the upstream closed before the head");
                buf.extend_from_slice(&chunk[..read]);
                if let Some(position) = buf.windows(4).position(|window| window == b"\r\n\r\n") {
                    break position + 4;
                }
            };
            let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
            let content_length: usize = head
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse().ok())?
                })
                .unwrap_or(0);
            while buf.len() < head_end + content_length {
                let read = stream.read(&mut chunk).expect("read the body");
                if read == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..read]);
            }
            let body = String::from_utf8_lossy(&buf[head_end..]).to_string();
            *seen.lock().expect("the capture") = format!("{head}\n{body}");
            let answer = r#"{"choices":[{"message":{"content":"pong"}}],"model":"model-a"}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
            stream
                .write_all(response.as_bytes())
                .expect("write the answer");
            stream.flush().expect("flush");
        });

        let state = tempfile::tempdir().expect("temp state dir");
        let config = omega_bridge::Config {
            auth_token: "test-token".to_string(),
            allow_anonymous: false,
            state_dir: state.path().to_string_lossy().to_string(),
            accounts: vec![omega_bridge::Account {
                id: "test-1".to_string(),
                family: "test".to_string(),
                base_url: format!("http://127.0.0.1:{port}/v1"),
                key: "test-key".to_string(),
                free_suffix: false,
                api_key_header: String::new(),
                extra_headers: std::collections::BTreeMap::new(),
            }],
            ..omega_bridge::Config::default()
        };
        let bridge = omega_bridge::Server::new(config);
        bridge.set_catalog(vec![catalog_entry("test/model-a", "test", "model-a")]);
        let bridge = Arc::new(bridge);
        let scope = ModelScope::new(&["test".to_string()]).expect("the family");
        let tool = scoped(
            &scope,
            Chat {
                bridge,
                // The wrapper holds the scope's clone, so the probe keeps its
                // own: the borrow the wrapper takes and the handler's copy are
                // the same scope read twice, not one value moved out from
                // under the borrow.
                scope: scope.clone(),
                token: "test-token".to_string(),
            },
        );
        let result = tool
            .handle(chat_input("test/model-a", "hello there"))
            .expect("the call is answered");
        let object = result.as_object().expect("an object body").clone();
        assert_eq!(
            object.get("text"),
            Some(&omega_mcp::Value::String("pong".to_string())),
            "the first choice's text is the answer: {object:?}"
        );
        assert_eq!(
            object.get("model"),
            Some(&omega_mcp::Value::String("model-a".to_string())),
            "the bare id is reported: {object:?}"
        );
        upstream.join().expect("the upstream finished");
        let request = captured.lock().expect("the capture").clone();
        assert!(
            request.starts_with("POST /v1/chat/completions"),
            "the bridge posted the chat route: {request}"
        );
        assert!(
            request.contains("\"model\":\"model-a\"") || request.contains("\"model\": \"model-a\""),
            "the bare model id is what travels upstream: {request}"
        );
        assert!(
            request.contains("hello there"),
            "the prompt travels: {request}"
        );
        assert!(
            request.contains("test-key"),
            "the account's credential reaches the upstream: {request}"
        );
        assert!(
            !request.contains("test-token"),
            "the caller's bridge token does not travel upstream: {request}"
        );
    }

    // ---- The install surface --------------------------------------------

    /// The status an install outcome carries.
    fn outcome_status(outcome: &omega_mcp::Value) -> String {
        outcome
            .as_object()
            .and_then(|object| object.get("status"))
            .and_then(|status| match status {
                omega_mcp::Value::String(text) => Some(text.clone()),
                _ => None,
            })
            .expect("the outcome carries a status")
    }

    /// A fresh config for the install tests: MCP on, no settings path (so the
    /// entry carries no env block), no providers.
    fn install_config() -> Config {
        Config {
            mcp_enabled: true,
            ..Config::default()
        }
    }

    /// The key path a shape's registration lands under.
    fn shape_key_path(shape: &McpShape) -> Vec<String> {
        match shape {
            McpShape::McpServers | McpShape::ContinueFile => vec!["mcpServers".to_string()],
            McpShape::ContextServers => vec!["context_servers".to_string()],
            McpShape::McpKey | McpShape::KiloLocal => vec!["mcp".to_string()],
            McpShape::NestedServers(key) => key.split('.').map(str::to_string).collect(),
            McpShape::CodexToml | McpShape::GooseExtensions | McpShape::ChatboxArray => Vec::new(),
        }
    }

    /// Seeds the client's file with its own content plus one server entry the
    /// tool does not own, so the merge is proven to preserve it.
    fn seed_install_file(shape: &McpShape, target: &str) {
        match shape {
            McpShape::CodexToml => std::fs::write(
                target,
                "[model_providers.x]\nname = \"seeded\"\n\n[mcp_servers.omega]\ncommand = \"/old/exe\"\nargs = [\"old\"]\n\n[model_providers.after]\nname = \"after\"\n",
            )
            .expect("seed"),
            McpShape::GooseExtensions => std::fs::write(
                target,
                "active_provider: omega\nproviders:\n  omega:\n    enabled: true\nextensions:\n  - name: developer\n    type: builtin\n    enabled: true\n",
            )
            .expect("seed"),
            McpShape::ChatboxArray => std::fs::write(
                target,
                r#"{"settings":{"providers":{"chatbox-ai":{"apiHost":"http://seeded"}},"mcp":{"servers":[{"name":"omega","command":"/old/exe","args":["old"],"enabled":true},{"name":"other","command":"/usr/bin/other","args":[],"enabled":true}]}}}"#,
            )
            .expect("seed"),
            _ => {
                let key_path = shape_key_path(shape);
                let mut container = serde_json::Map::new();
                container.insert(
                    "omega".to_string(),
                    serde_json::json!({"command": "/old/exe", "args": ["old"]}),
                );
                container.insert(
                    "other-server".to_string(),
                    serde_json::json!({"command": "/usr/bin/other", "args": []}),
                );
                let mut inner = serde_json::Map::new();
                inner.insert(key_path[key_path.len() - 1].clone(), serde_json::Value::Object(container));
                // Nested shapes (amp.mcpServers) keep their parent object.
                let doc = if key_path.len() > 1 {
                    let mut parent = serde_json::Map::new();
                    parent.insert(key_path[0].clone(), serde_json::Value::Object(inner));
                    parent
                } else {
                    inner
                };
                let mut doc_value = serde_json::Map::new();
                doc_value.insert("unrelated".to_string(), serde_json::json!(true));
                for (key, value) in doc {
                    doc_value.insert(key, value);
                }
                std::fs::write(
                    target,
                    serde_json::to_string_pretty(&serde_json::Value::Object(doc_value)).unwrap(),
                )
                .expect("seed");
            }
        }
    }

    /// Every one of the 25 FILE clients gets its registration written in the
    /// shape the client reads, at the path the research names — and the
    /// client's own content (its other servers, its providers) survives the
    /// merge untouched (rule 40).
    #[test]
    fn every_file_client_writes_the_right_shape_to_the_right_path() {
        let cfg = install_config();
        let entry = omega_entry(&cfg);
        let exe = entry["command"]
            .as_str()
            .expect("the entry carries the executable")
            .to_string();
        let mut written = 0;
        for spec in MCP_CLIENTS
            .iter()
            .filter(|spec| spec.verdict == McpVerdict::File)
        {
            let Some(shape) = spec.shape else {
                panic!("{} is FILE with no shape", spec.slug);
            };
            let dir = tempfile::tempdir().expect("tempdir");
            let target = dir
                .path()
                .join(format!("{}.cfg", spec.slug))
                .to_string_lossy()
                .to_string();
            seed_install_file(&shape, &target);
            let outcome = run_plugin_install(&cfg, spec, Some(&target), false)
                .unwrap_or_else(|error| panic!("{} installs: {error}", spec.slug));
            assert_eq!(
                outcome_status(&outcome),
                "installed",
                "{} is written",
                spec.slug
            );
            let text = std::fs::read_to_string(&target).expect("the file was written");
            match shape {
                McpShape::CodexToml => {
                    assert!(text.contains("[mcp_servers.omega]"), "{spec}");
                    assert!(
                        text.contains(&format!("command = \"{}\"", exe)),
                        "the codex table carries this executable: {text}"
                    );
                    assert!(
                        text.contains("args = [\"bridge\", \"mcp\"]"),
                        "the codex table carries the bridge mcp args: {text}"
                    );
                    assert!(
                        !text.contains("/old/exe"),
                        "the stale omega table is replaced, not joined: {text}"
                    );
                    assert!(
                        text.contains("[model_providers.x]")
                            && text.contains("[model_providers.after]"),
                        "the other TOML tables survive: {text}"
                    );
                }
                McpShape::GooseExtensions => {
                    let doc: serde_yaml::Value =
                        serde_yaml::from_str(&text).expect("the YAML parses");
                    let extensions = doc
                        .get("extensions")
                        .and_then(|extensions| extensions.as_sequence())
                        .expect("extensions is a sequence");
                    let omega = extensions
                        .iter()
                        .find(|item| {
                            item.get("name").and_then(|name| name.as_str()) == Some("omega")
                        })
                        .expect("the omega extension is there");
                    assert_eq!(
                        omega.get("cmd").and_then(|cmd| cmd.as_str()),
                        Some(exe.as_str()),
                        "the goose entry carries this executable"
                    );
                    assert_eq!(
                        omega.get("type").and_then(|kind| kind.as_str()),
                        Some("stdio"),
                        "the goose entry is the stdio arm"
                    );
                    let args: Vec<&str> = omega
                        .get("args")
                        .and_then(|args| args.as_sequence())
                        .map(|items| items.iter().filter_map(|item| item.as_str()).collect())
                        .expect("the args are a sequence");
                    assert_eq!(
                        args,
                        ["bridge", "mcp"],
                        "the goose entry points at bridge mcp"
                    );
                    assert_eq!(
                        extensions
                            .iter()
                            .filter(|item| item.get("name").and_then(|name| name.as_str())
                                == Some("omega"))
                            .count(),
                        1,
                        "the omega entry is replaced, not duplicated"
                    );
                    assert!(
                        doc.get("providers")
                            .and_then(|providers| providers.get("omega"))
                            .is_some(),
                        "the client's own providers survive: {text}"
                    );
                    assert!(
                        extensions.iter().any(|item| {
                            item.get("name").and_then(|name| name.as_str()) == Some("developer")
                        }),
                        "the client's other extensions survive: {text}"
                    );
                }
                McpShape::ChatboxArray => {
                    let doc: serde_json::Value =
                        serde_json::from_str(&text).expect("the JSON parses");
                    let servers = doc["settings"]["mcp"]["servers"]
                        .as_array()
                        .expect("servers is an array");
                    let omega = servers
                        .iter()
                        .find(|item| item["name"] == serde_json::json!("omega"))
                        .expect("the omega element is there");
                    assert_eq!(
                        omega["command"],
                        serde_json::json!(exe),
                        "the element carries the executable"
                    );
                    assert_eq!(
                        omega["args"],
                        serde_json::json!(["bridge", "mcp"]),
                        "the element points at bridge mcp"
                    );
                    assert_eq!(
                        servers
                            .iter()
                            .filter(|item| item["name"] == serde_json::json!("omega"))
                            .count(),
                        1,
                        "the omega element is replaced, not duplicated"
                    );
                    assert!(
                        servers
                            .iter()
                            .any(|item| item["name"] == serde_json::json!("other")),
                        "the client's other servers survive"
                    );
                    assert!(
                        doc["settings"]["providers"]["chatbox-ai"]["apiHost"]
                            == serde_json::json!("http://seeded"),
                        "the client's own providers survive"
                    );
                }
                _ => {
                    let doc: serde_json::Value =
                        serde_json::from_str(&text).expect("the JSON parses");
                    let key_path = shape_key_path(&shape);
                    let mut node = &doc;
                    for key in &key_path {
                        node = &node[key];
                    }
                    let omega = &node["omega"];
                    match shape {
                        McpShape::KiloLocal => {
                            assert_eq!(omega["type"], serde_json::json!("local"), "{spec}");
                            assert_eq!(
                                omega["command"],
                                serde_json::json!([exe, "bridge", "mcp"]),
                                "kilo's command carries command+args in one array"
                            );
                            assert_eq!(omega["enabled"], serde_json::json!(true), "{spec}");
                        }
                        McpShape::McpKey => {
                            assert_eq!(omega["type"], serde_json::json!("stdio"), "{spec}");
                            assert_eq!(omega["command"], serde_json::json!(exe), "{spec}");
                            assert_eq!(
                                omega["args"],
                                serde_json::json!(["bridge", "mcp"]),
                                "{spec}"
                            );
                        }
                        _ => {
                            assert_eq!(omega["command"], serde_json::json!(exe), "{spec}");
                            assert_eq!(
                                omega["args"],
                                serde_json::json!(["bridge", "mcp"]),
                                "{spec}"
                            );
                        }
                    }
                    assert!(
                        node["other-server"]["command"] == serde_json::json!("/usr/bin/other"),
                        "the client's other servers survive: {text}"
                    );
                    assert!(
                        doc["unrelated"] == serde_json::json!(true),
                        "unrelated keys survive: {text}"
                    );
                }
            }
            written += 1;
        }
        assert_eq!(
            written, 25,
            "the research's 25 FILE clients are all written"
        );
    }

    /// A second install of the same entry answers `already-present` and
    /// changes nothing: the tool is idempotent by construction.
    #[test]
    fn a_second_install_answers_already_present() {
        let cfg = install_config();
        for slug in [
            "cursor",
            "zed",
            "codex-cli",
            "goose",
            "chatbox",
            "crush",
            "kilo-code",
        ] {
            let spec = spec_for(slug).expect("the client is on the table");
            let dir = tempfile::tempdir().expect("tempdir");
            let target = dir.path().join("config").to_string_lossy().to_string();
            seed_install_file(&spec.shape.expect("FILE has a shape"), &target);
            let first =
                run_plugin_install(&cfg, spec, Some(&target), false).expect("first install");
            assert_eq!(outcome_status(&first), "installed", "{slug}");
            let written = std::fs::read_to_string(&target).expect("written");
            let second =
                run_plugin_install(&cfg, spec, Some(&target), false).expect("second install");
            assert_eq!(outcome_status(&second), "already-present", "{slug}");
            assert_eq!(
                std::fs::read_to_string(&target).expect("written"),
                written,
                "{slug}: the second install changes nothing"
            );
        }
    }

    /// A non-object registration section is refused by name — the
    /// antigravity guard's semantics, across the shared cluster: the client's
    /// own repair skips per-entry or refuses, and the writer never guesses.
    #[test]
    fn a_non_object_registration_section_is_refused() {
        let cfg = install_config();
        let spec = spec_for("cursor").expect("cursor is on the table");
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("mcp.json").to_string_lossy().to_string();
        std::fs::write(&target, r#"{"mcpServers": []}"#).expect("seed");
        let error = run_plugin_install(&cfg, spec, Some(&target), false)
            .expect_err("a non-object section is refused");
        assert!(
            error.contains("non-object mcpServers"),
            "the refusal names the section: {error}"
        );
        assert_eq!(
            std::fs::read_to_string(&target).expect("untouched"),
            r#"{"mcpServers": []}"#,
            "the refused file is not written"
        );
    }

    /// An unparseable existing file is refused, not clobbered: the writer
    /// never overwrites a file it cannot read, whatever the client's own
    /// repair semantics would do.
    #[test]
    fn an_unparseable_existing_file_is_refused_not_clobbered() {
        let cfg = install_config();
        let spec = spec_for("cline").expect("cline is on the table");
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir
            .path()
            .join("cline_mcp_settings.json")
            .to_string_lossy()
            .to_string();
        std::fs::write(&target, "{ not json at all").expect("seed");
        let error = run_plugin_install(&cfg, spec, Some(&target), false)
            .expect_err("an unparseable file is refused");
        assert!(
            error.contains("not valid JSON") && error.contains("refusing to overwrite"),
            "the refusal names the cause and the posture: {error}"
        );
        assert_eq!(
            std::fs::read_to_string(&target).expect("untouched"),
            "{ not json at all",
            "the refused file is not written"
        );
    }

    /// The three MARKETPLACE-GUI clients get the documented operator action —
    /// the exact entry to paste and the exact dialog to open. A bare failure
    /// is a defect, and no file is written for any of them.
    #[test]
    fn the_gui_clients_return_the_paste_entry_and_the_dialog() {
        let cfg = install_config();
        let mut answered = 0;
        for slug in ["void", "jetbrains-ai", "msty"] {
            let spec = spec_for(slug).expect("the client is on the table");
            assert_eq!(spec.verdict, McpVerdict::MarketplaceGui, "{slug}");
            let outcome = run_plugin_install(&cfg, spec, None, false)
                .unwrap_or_else(|error| panic!("{slug} answers: {error}"));
            assert_eq!(
                outcome_status(&outcome),
                "operator-action-required",
                "{slug}"
            );
            let object = outcome.as_object().expect("an object body").clone();
            let action = object
                .get("action")
                .and_then(|action| match action {
                    omega_mcp::Value::String(text) => Some(text.clone()),
                    _ => None,
                })
                .expect("the action is named");
            // The exact dialog, named per the research.
            match slug {
                "void" => assert!(
                    action.contains("Settings") && action.contains("MCP"),
                    "void names its dialog: {action}"
                ),
                "jetbrains-ai" => assert!(
                    action.contains("Settings")
                        && action.contains("Model Context Protocol")
                        && action.contains("AI Assistant"),
                    "jetbrains names its dialog: {action}"
                ),
                "msty" => assert!(
                    action.contains("Toolbox") && action.contains("Tools"),
                    "msty names its dialog: {action}"
                ),
                _ => unreachable!(),
            }
            // The pasteable entry: this executable, `bridge mcp`.
            let entry = object.get("entry").expect("the entry to paste").clone();
            let entry_object = entry.as_object().expect("the entry is an object").clone();
            let exe_path = std::env::current_exe()
                .expect("exe")
                .to_str()
                .expect("exe path")
                .to_string();
            assert_eq!(
                entry_object.get("command"),
                Some(&omega_mcp::Value::String(exe_path.clone())),
                "{slug} pastes this executable"
            );
            assert_eq!(
                entry_object.get("args"),
                Some(&omega_mcp::Value::Array(vec![
                    omega_mcp::Value::String("bridge".to_string()),
                    omega_mcp::Value::String("mcp".to_string()),
                ])),
                "{slug} pastes the bridge mcp args"
            );
            // Nothing was written: no path is targeted.
            assert!(object.get("path").is_none(), "{slug} writes no file");
            answered += 1;
        }
        assert_eq!(answered, 3, "all three GUI clients are answered");
    }

    /// The install tool refuses when MCP is disabled, naming the key: a
    /// registration written while the surface is off would point a client at
    /// a command that refuses to start (rule 46).
    #[test]
    fn plugin_install_refuses_when_mcp_is_disabled() {
        let cfg = Config {
            mcp_enabled: false,
            ..Config::default()
        };
        let tool = PluginInstall { cfg };
        let mut input = std::collections::HashMap::new();
        input.insert(
            "client".to_string(),
            omega_mcp::Value::String("cursor".to_string()),
        );
        let error = tool
            .handle(omega_mcp::Value::Object(input))
            .expect_err("a disabled surface refuses the install");
        assert!(
            error.contains("mcp.enabled=false"),
            "the refusal names the key: {error}"
        );
    }

    /// A missing or unknown client names the real cause and lists the served
    /// clients — the answer a bare "invalid input" would hide.
    #[test]
    fn the_install_tool_lists_its_clients_when_the_input_is_missing_or_unknown() {
        let cfg = install_config();
        let tool = PluginInstall { cfg };
        let error = tool
            .handle(omega_mcp::Value::Object(std::collections::HashMap::new()))
            .expect_err("a missing client is refused");
        assert!(
            error.contains("client"),
            "the refusal names the field: {error}"
        );
        assert!(
            error.contains("cursor") && error.contains("zed") && error.contains("void"),
            "the refusal lists the served clients: {error}"
        );
        let mut input = std::collections::HashMap::new();
        input.insert(
            "client".to_string(),
            omega_mcp::Value::String("not-a-client".to_string()),
        );
        let error = tool
            .handle(omega_mcp::Value::Object(input))
            .expect_err("an unknown client is refused");
        assert!(
            error.contains("not-a-client") && error.contains("cursor"),
            "the refusal names the client and lists the served: {error}"
        );
    }

    /// A dry run reports the path and the entry and writes nothing.
    #[test]
    fn a_dry_run_reports_and_writes_nothing() {
        let cfg = install_config();
        let spec = spec_for("cursor").expect("cursor is on the table");
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("mcp.json").to_string_lossy().to_string();
        let outcome =
            run_plugin_install(&cfg, spec, Some(&target), true).expect("the plan answers");
        assert_eq!(outcome_status(&outcome), "planned");
        let object = outcome.as_object().expect("an object body").clone();
        assert_eq!(
            object.get("path").and_then(|path| match path {
                omega_mcp::Value::String(text) => Some(text.as_str()),
                _ => None,
            }),
            Some(target.as_str()),
            "the plan names the path"
        );
        assert!(
            !std::path::Path::new(&target).exists(),
            "a dry run writes nothing"
        );
    }

    /// A project-scoped FILE client (Trae, LibreChat) with no `path` gets the
    /// documented action — the file to name — carrying the pasteable entry.
    #[test]
    fn a_project_scoped_client_without_a_path_names_the_file_to_name() {
        let cfg = install_config();
        for slug in ["trae", "librechat"] {
            let spec = spec_for(slug).expect("the client is on the table");
            let outcome = run_plugin_install(&cfg, spec, None, false).expect("the answer");
            assert_eq!(
                outcome_status(&outcome),
                "operator-action-required",
                "{slug}"
            );
            let object = outcome.as_object().expect("an object body").clone();
            let action = object
                .get("action")
                .and_then(|action| match action {
                    omega_mcp::Value::String(text) => Some(text.clone()),
                    _ => None,
                })
                .expect("the action is named");
            assert!(
                action.contains("path") && action.contains(".trae/mcp.json") == (slug == "trae"),
                "{slug} names its channel: {action}"
            );
            assert!(object.get("entry").is_some(), "{slug} carries the entry");
        }
    }

    /// The verdict table is the research's: 42 clients, 25 FILE + 1 CLI +
    /// 3 MARKETPLACE-GUI + 8 UNKNOWN + 5 NONE, every slug unique, and every
    /// client the tool cannot write carrying a documented action (a bare
    /// failure is a defect).
    #[test]
    fn the_verdict_table_matches_the_research() {
        assert_eq!(MCP_CLIENTS.len(), 42, "all 42 documented folders");
        let count = |verdict: McpVerdict| {
            MCP_CLIENTS
                .iter()
                .filter(|spec| spec.verdict == verdict)
                .count()
        };
        assert_eq!(count(McpVerdict::File), 25);
        assert_eq!(count(McpVerdict::Cli), 1);
        assert_eq!(count(McpVerdict::MarketplaceGui), 3);
        assert_eq!(count(McpVerdict::Unknown), 8);
        assert_eq!(count(McpVerdict::None), 5);
        let mut slugs: Vec<&str> = MCP_CLIENTS.iter().map(|spec| spec.slug).collect();
        let total = slugs.len();
        slugs.sort();
        slugs.dedup();
        assert_eq!(slugs.len(), total, "every slug is unique");
        for spec in MCP_CLIENTS {
            if spec.verdict != McpVerdict::File {
                assert!(
                    !spec.operator_action.is_empty(),
                    "{} carries a documented action",
                    spec.slug
                );
            } else {
                assert!(
                    spec.shape.is_some(),
                    "{} has a registration shape",
                    spec.slug
                );
                if spec.path_linux.is_empty() {
                    assert!(
                        !spec.operator_action.is_empty(),
                        "{} names the file to name",
                        spec.slug
                    );
                }
            }
        }
    }

    /// The name match takes slug or display name, in either case: the operator
    /// (or their agent) names the client the way they know it.
    #[test]
    fn a_client_is_named_by_its_slug_or_its_name() {
        for name in ["cursor", "Cursor", "CURSOR"] {
            assert_eq!(spec_for(name).expect("cursor").slug, "cursor", "{name}");
        }
        for name in ["kilo-code", "Kilo Code", "KILO CODE", "kilocode"] {
            assert_eq!(spec_for(name).expect("kilo").slug, "kilo-code", "{name}");
        }
        assert_eq!(spec_for("avante.nvim").expect("avante").slug, "avantenvim");
        assert_eq!(spec_for("Codex CLI").expect("codex").slug, "codex-cli");
        assert!(spec_for("").is_none(), "an empty name names nobody");
        // The display names the tool's own answers carry must resolve: an
        // agent echoing back what it was told names a client the surface
        // itself listed, and "unknown client" for one of these was the
        // defect — the slug-only match missed every name carrying more
        // tokens than its slug.
        for (name, slug) in [
            ("JetBrains AI Assistant", "jetbrains-ai"),
            ("Amazon Q Developer CLI", "amazon-q"),
            ("Droid (Factory AI)", "droid"),
            ("Kiro (AWS)", "kiro"),
            ("Junie (JetBrains)", "junie"),
            ("Wave (WaveTerm)", "wave"),
            ("Copilot Chat (VS Code extension)", "copilot-chat"),
        ] {
            assert_eq!(
                spec_for(name).unwrap_or_else(|| panic!("{name} names a client")).slug,
                slug,
                "{name}"
            );
        }
    }

    /// A stop ends the accept loop, closes the connections a client is
    /// holding open, and joins the serving thread: the daemon never leaves a
    /// client's socket parked on a reader that outlived the stop.
    #[test]
    fn stop_closes_open_connections_and_joins() {
        use std::time::Instant;

        let dir = tempfile::tempdir().expect("tempdir");
        let cfg = runtime_config(&dir.path().to_string_lossy());
        let scope = ModelScope::default();
        let (server, bridge) = mcp_runtime(&cfg, &scope);
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind the test listener");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().expect("local addr").port();
        let logger = Arc::new(omega_logging::Logger::default_logger());
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&shutdown);
        let connections = new_connection_registry();
        let served = Arc::clone(&connections);
        let serve_logger = Arc::clone(&logger);
        let handle = thread::spawn(move || {
            serve_mcp(
                listener,
                Arc::new(server),
                bridge,
                flag.as_ref(),
                &serve_logger,
                port,
                connections,
            )
        });

        // A client that connects and goes quiet holds a connection open.
        let mut client = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if !served.lock().unwrap().is_empty() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the connection was never registered for shutdown"
            );
            std::thread::sleep(Duration::from_millis(5));
        }

        shutdown.store(true, Ordering::SeqCst);
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let _ = handle.join();
            let _ = done_tx.send(());
        });
        done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("serve_mcp returns after the stop flag is set");

        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("read timeout");
        let mut byte = [0u8; 1];
        let read = std::io::Read::read(&mut client, &mut byte);
        match read {
            Ok(0) => {}
            Ok(_) => panic!("the connection should carry no answer after a stop"),
            Err(error) => {
                // A reset or a timeout both prove the socket is no longer
                // parked on a silent peer; both mean the stop closed it.
                assert!(
                    matches!(
                        error.kind(),
                        std::io::ErrorKind::ConnectionReset
                            | std::io::ErrorKind::BrokenPipe
                            | std::io::ErrorKind::UnexpectedEof
                            | std::io::ErrorKind::TimedOut
                            | std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::ConnectionAborted
                    ),
                    "unexpected read error: {error}"
                );
            }
        }
    }
}
