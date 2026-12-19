//! Rust port of Go package `omega/internal/autosvc` — the Omega auto-services
//! daemon.
//!
//! ## What the daemon does
//!
//! The daemon probes the configured provider accounts, keeps the model
//! allowlists of every downstream coding agent fresh, strips base64 media and
//! control bytes out of Crush's session databases (a single NUL byte makes a
//! provider reject the whole request with a 422), and can serve the in-process
//! provider bridge alongside all of that.
//!
//! ## Go files ported here
//!
//! | Go file | Rust module |
//! |---|---|
//! | `cli.go` | [`cli`] |
//! | `config.go` | [`config`] |
//! | `env.go` | [`env`] |
//! | `keyfile.go` | [`keyfile`] |
//! | `files.go` | [`files`] |
//! | `lock_unix.go` / `lock_windows.go` | [`files`] (the platform work is [`omega_fslock`]'s) |
//! | `replace_unix.go` / `replace_windows.go` | [`omega_fsx::replace`] |
//! | `mediafix.go` | [`mediafix`] |
//! | `updatecmd.go` | [`updatecmd`] |
//! | `clients.go` / `zed.go` / `goose.go` / `claude.go` / `crushrc.go` /
//! | `deepai.go` / `providerjson.go` | [`clients`] |
//! | `projectcli.go` / `projectconfig.go` | [`projectcmd`] |
//! | `cli.go`'s `runFeed` (over `internal/feed`) | [`feedcmd`] |
//! | `bridgecmd.go`'s `case "mcp"` (the one-instance MCP surface) | [`bridgemcp`] |
//!
//! ## What is here
//!
//! Every command group the daemon serves is ported: the eight client writers
//! ([`clients`]), `configcmd`, `register`, `recover`, `agents`, `token`,
//! `feed`, `project`, the recovery registry ([`recovery`]) and the bridge's
//! MCP surface ([`bridgemcp`]). The HTTP bridge itself lives in
//! `omega-bridge`; the `omega-auto-services` binary wraps its server in the
//! [`cli::BridgeRuntime`] seam and hands it to [`cli::DaemonSurfaces`]. The
//! CLI module ([`cli`]) drives the daemon through two injected seams — a
//! [`cli::DaemonService`] and a [`cli::ClientWriters`] — so the run loop, the
//! lock choreography and the command surface can be tested without a live
//! provider.
//!
//! ## Concurrency
//!
//! Go's daemon is a `select` loop over six tickers/channels; this port is std
//! only (no tokio), so the loop is a plain thread that blocks on a
//! [`std::sync::mpsc`] channel plus [`std::sync::mpsc::RecvTimeout`] for the
//! tickers, and the media fix runs on its own thread. Where the shape differs
//! from Go's, the difference is documented on the function.

pub mod agents;
pub mod bridgemcp;
/// The probe-before-register gate: what a probe learned about one model, and
/// whether that is enough to register it (rule 38).
pub mod capability;
pub mod cli;
pub mod clients;
pub mod config;
pub mod configcmd;
pub mod env;
pub mod envrefresh;
pub mod feedcmd;
pub mod files;
pub mod installcmd;
pub mod keyfile;
pub mod mediafix;
pub mod mediafix_store;
pub mod paths;
pub mod projectcmd;
pub mod recover;
pub mod recovery;
pub mod register;
pub mod service;
pub mod status;
pub mod token;
pub mod updatecmd;
pub mod writers;

pub use config::Config;
