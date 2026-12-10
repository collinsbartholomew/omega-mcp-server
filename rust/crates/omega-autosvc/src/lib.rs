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
//!
//! ## What is deliberately not here yet
//!
//! The probing service (`service.go`), the eight client writers
//! (`clients.go`, `zed.go`, `goose.go`, `claude.go`, `crushrc.go`,
//! `providerjson.go`, `deepai.go`), the bridge (`bridgecmd.go`) and the
//! remaining command groups (`configcmd.go`, `register.go`, `recover.go`,
//! `agents.go`, `projectcli.go`, `token.go`) belong to later milestones. The
//! CLI module ([`cli`]) therefore drives the daemon through two injected
//! seams — a [`cli::DaemonService`] and a [`cli::ClientWriters`] — so the run
//! loop, the lock choreography and the command surface are already the real
//! ones and a later milestone fills in the two halves.
//!
//! ## Concurrency
//!
//! Go's daemon is a `select` loop over six tickers/channels; this port is std
//! only (no tokio), so the loop is a plain thread that blocks on a
//! [`std::sync::mpsc`] channel plus [`std::sync::mpsc::RecvTimeout`] for the
//! tickers, and the media fix runs on its own thread. Where the shape differs
//! from Go's, the difference is documented on the function.

pub mod cli;
pub mod config;
pub mod env;
pub mod envrefresh;
pub mod files;
pub mod installcmd;
pub mod keyfile;
pub mod mediafix;
pub mod paths;
pub mod status;
pub mod token;
pub mod updatecmd;

pub use config::Config;
