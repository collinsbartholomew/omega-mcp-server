//! adapters/aider.rs — aider's declarative recovery record.
//!
//! Aider is the multi-provider case the adapter split was built for. It is not
//! account-gated: `--model <provider>/<model>` chooses the provider by model
//! string, any litellm-supported provider is reachable, and a key arrives
//! through four channels — the `<PROVIDER>_API_KEY` environment variable, a
//! `.env` in the home dir, git root or cwd (or `--env-file <path>`), `--api-key
//! provider=key`, and, for OpenAI and Anthropic only,
//! `openai-api-key:`/`anthropic-api-key:` in `~/.aider.conf.yml`
//! (`aider/behaviours.md:23-32`; `clients.rs:2060-2066` confirms no MCP surface
//! exists, so no trust or registration class applies either).
//!
//! That is why this file keeps the two vocabularies apart with unusual care.
//! Every provider status aider relays — its whole `exceptions.py` catalogue,
//! read at commit `5dc9490` (`status-codes.md:53-92`) — is the **provider**
//! vocabulary and is never reported here as a client failure. The classes this
//! record owns are aider's own runtime blocks: a config that will not parse,
//! a key that will not authenticate, an endpoint its own config names as dead,
//! and a balance its account cannot cover. A provider rate limit that clears
//! itself is retried in place by aider's own loop (`RateLimitError`,
//! `Timeout`, `BadGatewayError`, `ServiceUnavailableError`, `InternalServerError`,
//! `APIConnectionError`, `RouterRateLimitError` — retried, `status-codes.md:63-88`)
//! and is **not** one of this record's finding classes: it is the provider's
//! own answer, not a runtime block of aider's.
//!
//! The artifacts, resolved per platform off the already-resolved home (rule 54
//! — the shape logic lives in one place): `~/.aider.conf.yml`,
//! `~/.aider.model.settings.yml`, `~/.aider.model.metadata.json`, the litellm
//! metadata cache under `~/.aider/caches/`, and the OAuth key store
//! `~/.aider/oauth-keys.env` (`README.md:10-13`, `behaviours.md:38-42,43,98`).
//!
//! What is deliberately absent, and why: no backup set (the docs name no
//! backup, quarantine or rotation of its own, so `CONFIG-CORRUPT`'s restore
//! verb has no source and reports manual); no lock file, no session database,
//! no trust store and no env coercion rows (none is documented — inventing one
//! would manufacture a finding); and no repo-scoped artifacts, because
//! `.aider.input.history`, `.aider.chat.history.md` and
//! `.aider.tags.cache.v{CACHE_VERSION}` live beside the code at the git root or
//! cwd, which the home-resolved sweep cannot name (`behaviours.md:98`).
//!
//! Named, with the route out, and no registry class to carry them. Every one of
//! these is documented, and each leaves the operator with an action rather than
//! a bare failure:
//!
//! - *Start-up exit 1, none of them config corruption* (`status-codes.md:31-50`):
//!   `Invalid --set-env format`/`Invalid --api-key format`/`Invalid alias format`
//!   (`ENV_VAR_NAME=value`, `provider=key`, `alias:model-name`), `Message file not
//!   found`/`Error reading message file`, `No --test-cmd provided`, `{fname} is a
//!   directory, not provided alone`, a directory with `--no-git`,
//!   `Unable to parse --lint-cmd` (the shape is `"language: cmd --args ..."`),
//!   `UnknownEditFormat` (use a known edit format, the client offers the URL),
//!   a coder-construction `ValueError` (fix the configuration it names), the
//!   OpenRouter path (`Unable to proceed without an OpenRouter API key`,
//!   `OpenRouter authentication seemed successful, but the key is still
//!   missing.` — retry the login), no model selectable (`select_default_model`
//!   returns falsy; pass `--model` and/or set a provider key), and the
//!   first-run synchronous import failure (`Error loading required imports. Did
//!   you install aider properly?` → repair the install). Argparse's exit 2 is
//!   a usage error, and `--just-check-update` exit 1 means "an update exists" —
//!   neither is a crash, so neither may be read as one.
//! - *Turn level* (`messages.md:74-88`, `behaviours.md:60-67`):
//!   `Retrying in {retry_delay:.1f} seconds...` (wait; do not resend),
//!   `Your estimated chat context of {t} tokens exceeds the {max} token limit`
//!   with `Try to proceed anyway?` (decline requires `/drop` or `/clear`), the
//!   token-limit report after `ContextWindowExceededError` (never retried — drop
//!   files, clear history, or split files), `FinishReasonLength exception: you
//!   sent too many tokens` (use a prefill-capable model or raise the output
//!   limit), any other exception (traceback plus `{str(err)}`, the turn aborts),
//!   and a mid-stream failure that restarts the whole request. Ctrl-C is benign
//!   (`I see that you interrupted my previous reply.`).
//! - *Git, which aider uses as its substrate* (`status-codes.md:47`,
//!   `messages.md:48-54`): `Unable to read git repository, it may be corrupt?`
//!   (repair or `--no-git`), `The git repo does not seem to have a working tree?`
//!   (use a worktree), `Aider only works with git repos with version number 1 or
//!   2.` (convert with `git update-index --index-version=2` or pass `--no-git`),
//!   unset `user.name`/`user.email` (`git config user.name "…"`,
//!   `git config user.email "…"`), `.gitignore` read/write failure
//!   (`--no-gitignore`), and auto-commit mutating git history on an agentic run
//!   (`--dry-run` prints `Dry run enabled, skipping commit.`) — a side effect the
//!   tool never triggers, because the tool never runs the client).
//! - *Provider-side, status vocabulary* (`status-codes.md:53-92`): the retryable
//!   set aider's own loop retries with a 0.125→60s doubling and no jitter
//!   (`APIConnectionError`, `APIError`, `APIResponseValidationError`,
//!   `AzureOpenAIError`, `BadGatewayError`, `InternalServerError`,
//!   `InvalidRequestError`, `JSONSchemaValidationError`, `OpenAIError`,
//!   `RateLimitError`, `RouterRateLimitError`, `ServiceUnavailableError`,
//!   `UnprocessableEntityError`, `UnsupportedParamsError`, `Timeout`,
//!   `ContentPolicyViolationError`, `BudgetExceededError`); the terminal set that
//!   stops the turn without a retry (`AuthenticationError`,
//!   `PermissionDeniedError`, `BadRequestError`, `ImageFetchError`,
//!   `NotFoundError`, `ContextWindowExceededError`); the Copilot token-exchange
//!   failure (`GitHub Copilot API request failed (Status: {code})`, a non-200 or
//!   a missing `token` field — a 401/403 there is `CREDENTIAL-INVALID`, a 5xx is
//!   transient); and the payload family the operator's own list names — too many
//!   images, an image too large, a malformed base64 image, a prompt past the
//!   context window, a parameter unsupported for the model, a model not enabled
//!   on the account, a content-moderation refusal. Aider's table maps those to
//!   `BadRequestError`/`UnprocessableEntityError`/`UnsupportedParamsError`/
//!   `NotFoundError`/`ContentPolicyViolationError` and says nothing more; the
//!   per-family limits live in `rust/docs/providers/<FAMILY>/`, which is where
//!   each remedy is read from, and `UnsupportedParamsError` has one client-side
//!   remedy — remove the offending parameter via `extra_params` in
//!   `~/.aider.model.settings.yml` (`behaviours.md:29`).
//! - *Silent degraders*: `Unable to count tokens: {err}` (token/cost reporting
//!   degraded while the request proceeds), and `simple_send_with_retries`
//!   returning `None` instead of raising, so a repo-map or commit-message call
//!   that gives up simply skips work (`behaviours.md:45,66`).

use crate::recovery::adapters::{Adapter, Artifact, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// Aider's declarative recovery record.
///
/// The five home-scoped artifacts it names, the classes it exhibits, and the
/// operator-action wording for the ones the tool will not write. A client whose
/// entire config surface is files the tool can read is a client whose failures
/// are detectable; a client whose recovery preserves nothing is a client whose
/// findings must always name the route out (rule 51).
pub fn aider(home: &str) -> Adapter {
    Adapter {
        slug: "aider",
        display: "Aider",
        artifacts: vec![
            Artifact {
                id: "config",
                path: aider_config_path(home),
                // `.aider.conf.yml` is YAML, so the declared shape is the shape the
                // client parses: a semantic check under the right grammar, and the
                // `yes:` footgun is a line scan rather than a parse.
                shape: Shape::Yaml,
                // Aider documents no backup of its own, so a repair has nothing to
                // restore from and the class reports manual: fixing this file is the
                // operator's, never the tool's.
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "model-settings",
                path: aider_model_settings_path(home),
                // `.aider.model.settings.yml` is YAML, and it is the file whose
                // deep-merged `extra_params` can carry an `api_base`: the endpoint
                // surface for a custom base URL, as well as the file whose bad YAML
                // aborts startup.
                shape: Shape::Yaml,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "model-metadata",
                path: aider_model_metadata_path(home),
                // `.aider.model.metadata.json` is JSON5. The declared shape is the
                // closest the registry carries; a JSON5 file with comments or
                // trailing commas parses under aider's reader and not under the
                // registry's, so a comment-bearing metadata file is a
                // false-positive risk this record declares and documents rather
                // than a file the tool refuses to name.
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "model-cache",
                path: aider_model_cache_path(home),
                // The one home-scoped data store aider fetches and keeps: litellm's
                // model_prices_and_context_window.json, cached with a 24h TTL and
                // refetched from raw.githubusercontent.com on expiry
                // (`behaviours.md:43`). A truncated or truncated-tail cache is the
                // "expected file gone or truncated" runtime failure, and its remedy
                // differs from the configs': delete the cache, because an absent
                // entry only degrades to `Warning for {model}: Unknown context window
                // size and costs, using sane defaults.` (`messages.md:42`,
                // `behaviours.md:53`).
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "credentials",
                path: aider_oauth_keys_path(home),
                // `~/.aider/oauth-keys.env` is the file-backed key store: the
                // OAuth-acquired keys live there, and the home/git-root/cwd `.env`
                // files load after it with `override=True`, so a repo-local `.env`
                // can restate a key and beat it (`behaviours.md:40,87`).
                // Presence-checked only: a credential is never written, copied,
                // migrated or blanked by the tool.
                shape: Shape::SecretStore,
                gate_installed: true,
                credential_keys: &[
                    "OPENROUTER_API_KEY",
                    "OPENAI_API_KEY",
                    "ANTHROPIC_API_KEY",
                    "GEMINI_API_KEY",
                    "DEEPSEEK_API_KEY",
                    "GITHUB_COPILOT_TOKEN",
                ],
                ..Artifact::bare()
            },
        ],
        // Nothing self-heals: aider documents no recovery of its own that
        // resets or restores anything. Its own retry loop covers the provider
        // half (a rate-limited provider clears itself; the registry's classes
        // are for aider's own runtime blocks, not for a provider's transient
        // answer), and the litellm cache refetch is a TTL refresh, not a repair.
        self_heals: vec![],
        // What aider hides: a missing key is a startup warning and a failure at
        // the first call, and a dead endpoint or an exhausted balance does not
        // stop the process either — the tool is the only alarm these have.
        degrades_silently: vec![
            FailureClass::CredentialInvalid,
            FailureClass::ProviderEndpointDead,
            FailureClass::ProviderQuotaExhausted,
        ],
        // What stops the client outright: a config that will not parse. Three
        // documented paths reach it (`status-codes.md:31-33`), and none of them
        // is a provider status.
        fatal: vec![FailureClass::ConfigCorrupt],
        unresearched: false,
    }
}

/// `~/.aider.conf.yml`, the primary config, on all three platforms.
///
/// The home layer is the same path on Linux, macOS and Windows
/// (`README.md:10-13`), so no platform branch exists here; the file's
/// project-local layers — the same name at the git root and the cwd, where
/// "files loaded last will take priority" (`behaviours.md:38`) — are
/// per-invocation facts the home-resolved sweep cannot name, and the doc
/// comment above says so rather than letting a path guess stand in for them.
pub fn aider_config_path(home: &str) -> String {
    home_path(home, ".aider.conf.yml")
}

/// `~/.aider.model.settings.yml`, the per-model settings searched home → git
/// root → cwd (`behaviours.md:41`); the home layer is named, and the project
/// layers are per-invocation.
pub fn aider_model_settings_path(home: &str) -> String {
    home_path(home, ".aider.model.settings.yml")
}

/// `~/.aider.model.metadata.json`, the user's metadata supplement merged with
/// the bundled resource and litellm's catalogue (`behaviours.md:30`).
pub fn aider_model_metadata_path(home: &str) -> String {
    home_path(home, ".aider.model.metadata.json")
}

/// `~/.aider/caches/model_prices_and_context_window.json`, the litellm metadata
/// cache (`behaviours.md:43`).
///
/// The directory is documented; the local filename is litellm's own resource
/// name, the one fact this record infers from "cached under `~/.aider/caches/`".
/// A name that differs is not a defect: the runner skips an artifact it cannot
/// read, so the inference is skip-safe and never synthesises a path the host
/// does not have.
pub fn aider_model_cache_path(home: &str) -> String {
    home_path(home, ".aider/caches/model_prices_and_context_window.json")
}

/// `~/.aider/oauth-keys.env`, where the OpenRouter device flow's acquired key
/// lands (`behaviours.md:40,87`).
pub fn aider_oauth_keys_path(home: &str) -> String {
    home_path(home, ".aider/oauth-keys.env")
}

/// Whether a config file carries aider's documented `yes:` footgun.
///
/// A line starting with `yes:` is a YAML 1.1 boolean key, and argparse reads it
/// back as a `bool` and dies on `bool`/`object`/`has no attribute strip`. Aider
/// catches that specific `AttributeError`, scans its config files for the line,
/// prints `Configuration error detected.` / `The file {file} contains a line
/// starting with 'yes:'` / `Please replace 'yes:' with 'yes-always:' in this
/// file.` and returns 1 (`status-codes.md:33`, `main.py:43-57,482-486`).
///
/// This is a line scan, not a parse, because the two grammars disagree: PyYAML
/// reads `yes:` as the boolean `True` and breaks, while a YAML 1.2 reader reads
/// the string key `"yes"` and succeeds. Indentation is trimmed because
/// configargparse flattens the document before argparse sees it, so a nested
/// `yes:` key reaches argparse as the same boolean. Aider's own guidance is
/// narrower than that — its scan re-raises when it finds no unindented match —
/// which this predicate records as a documented gap rather than imitating.
pub fn config_file_says_yes(text: &str) -> bool {
    text.lines()
        .any(|line| line.trim_start().starts_with("yes:"))
}

/// `CONFIG-CORRUPT`: what the operator does when a config will not parse.
///
/// The exact destination is the file aider names itself, and the exact action
/// for the one documented footgun is the rename aider prints. The restore verb
/// has no source here — aider documents no backup or quarantine — so this
/// string is the route out, and it also says why deleting the config is not
/// one (`select_default_model` returns falsy with no model, exit 1).
pub const OPERATOR_ACTION_CONFIG_CORRUPT: &str = "Operator action required: a config file does not parse, so aider exits 1 before the \
     session starts. Aider names the file itself: `Error loading aider model settings: {e}` \
     for `~/.aider.model.settings.yml`, `Error loading model metadata models: {e}` for \
     `~/.aider.model.metadata.json`, and a YAML `yes:` key is reported as \
     `Configuration error detected.` / `The file {file} contains a line starting with \
     'yes:'` / `Please replace 'yes:' with 'yes-always:' in this file.` — rename the key in \
     the file aider names. Aider documents no backup and no quarantine of its own config, \
     so there is nothing to restore from: repair the file by hand and rerun, or pass \
     `--config <file>` to load one file and skip the search (which also skips the git-root \
     and cwd layers). Deleting the config is not a remedy by itself — with no `--model` and \
     no usable key, `select_default_model` returns falsy and aider still exits 1. A \
     truncated `~/.aider/caches/model_prices_and_context_window.json` is the same class, and \
     the remedy there is to delete the cache: the metadata is refetched from \
     raw.githubusercontent.com on the 24h TTL, and an absent entry only degrades to \
     `Warning for {model}: Unknown context window size and costs, using sane defaults.` \
     No configuration change was made.";

/// `CREDENTIAL-INVALID`: what the operator does when a key will not authenticate.
///
/// The four channels are named with the switch and the variable, because that
/// is the destination; and the OpenRouter path names the client's own re-entry
/// (its device flow) rather than a generic "set a key". Nothing here is a
/// subscription, a plan or a quota — a bad key is a client-side state, and the
/// provider's `AuthenticationError` is what relayed it.
pub const OPERATOR_ACTION_CREDENTIAL_INVALID: &str = "Operator action required: aider could not authenticate the key. Its own catalogue \
     prints `The API provider is not able to authenticate you. Check your API key.` for an \
     `AuthenticationError` and `Permission was denied. Check your API key and/or \
     credentials.` for a `PermissionDeniedError`, and neither is retried. Re-enter the key \
     through one of the four channels aider documents: the `<PROVIDER>_API_KEY` \
     environment variable; a `.env` in the home dir, the git root or the cwd (or \
     `--env-file <path>`); `--api-key provider=key`; or — for OpenAI and Anthropic only — \
     `openai-api-key:` / `anthropic-api-key:` in `~/.aider.conf.yml`. For an `openrouter/` \
     model the re-entry is aider's own device flow: run aider and accept the OpenRouter \
     offer, or set `OPENROUTER_API_KEY`. A missing key is only a warning at startup \
     (`Warning: {model} expects these environment variables`, each key listed `Set` / \
     `Not set`), so it surfaces at the first call rather than at launch — and on Windows a \
     key just `setx` needs a terminal restart before aider can see it. Watch the channel \
     order: the home/git-root/cwd `.env` files each load with `override=True` and \
     `~/.aider/oauth-keys.env` loads first, so a repo-local `.env` can restate a key and \
     beat a fresh OAuth one — clear the overriding entry too. The tool never writes a \
     credential. No configuration change was made.";

/// `PROVIDER-ENDPOINT-DEAD`: a provider in aider's own configuration names an
/// endpoint the offline registry condemns.
///
/// The provider vocabulary, from the client's side: the finding names the host
/// in the operator's config, the registry's own words are the reason, and the
/// route out is the base-URL channel that carries it. This is never phrased as
/// a client crash, and the tool never repoints a correct config.
pub const OPERATOR_ACTION_PROVIDER_ENDPOINT_DEAD: &str = "Operator action required: a provider in aider's configuration names an endpoint that \
     is gone — the offline registry's own words for that host are the reason, quoted in \
     the finding. Aider reaches it through any channel that sets a base URL: \
     `openai-api-base:` in `~/.aider.conf.yml`, `--openai-api-base <url>`, \
     `--set-env <PROVIDER>_API_BASE=<url>`, `<PROVIDER>_API_BASE` in `.env`, or \
     `extra_params.api_base` in `.aider.model.settings.yml`. Repoint or remove that entry. \
     A `NotFoundError` is the same route — aider's own text is `Check \
     --openai-api-base/model name` — and `Error fetching openrouter info: {e}` names the \
     same network/key destination for the OpenRouter model listing. No configuration \
     change was made and none would help.";

/// `PROVIDER-QUOTA-EXHAUSTED`: the account's balance or budget cannot serve the
/// model.
///
/// A hard block in the provider vocabulary, named with the destination the
/// provider owns and the client's own catalogue quote. It says nothing about
/// subscriptions or plans aider cannot see; it names credits, the billing page,
/// and why no wait clears it.
pub const OPERATOR_ACTION_PROVIDER_QUOTA_EXHAUSTED: &str = "Operator action required: the account's quota or balance with the provider is \
     exhausted. Aider's own catalogue names the case: an `APIError` carrying \
     `\"insufficient credits\"` and `\"code\":402` prints `Insufficient credits with the \
     API provider. Please add credits.` and is not retried. Add credits at that \
     provider's own billing page — aider has no in-tool remedy, and no wait, account \
     rotation or configuration change clears a balance. A budget cap reached the same way \
     is the same block and not a throttle: aider's table marks `BudgetExceededError` \
     retryable, so aider backs off nine times and then stops, which is why this is \
     reported rather than waited out. No configuration change was made and none would \
     help.";

/// The hard-block wording this file owns, for the classes aider documents that
/// the tool cannot repair on its own.
///
/// `None` for every other class: aider either does not exhibit it or it is
/// named in the module's doc comment rather than carried by a class, and the
/// shared generic arm then supplies the template tail. The intended call site
/// is the per-client dispatch the coordinator wires into `mcp.rs`'s
/// `operator_action` (see this repository's build notes): a client-agnostic
/// match cannot name a per-client destination, and a destination-less action
/// is a defect.
pub fn operator_action(class: FailureClass) -> Option<&'static str> {
    match class {
        FailureClass::ConfigCorrupt => Some(OPERATOR_ACTION_CONFIG_CORRUPT),
        FailureClass::CredentialInvalid => Some(OPERATOR_ACTION_CREDENTIAL_INVALID),
        FailureClass::ProviderEndpointDead => Some(OPERATOR_ACTION_PROVIDER_ENDPOINT_DEAD),
        FailureClass::ProviderQuotaExhausted => Some(OPERATOR_ACTION_PROVIDER_QUOTA_EXHAUSTED),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic home: no real username and no machine-specific path, which
    /// the corpus's rule forbids in a test, and `home_path` does the joining
    /// so the expected value carries the host's own separator.
    const HOME: &str = "/tmp/aider-home";

    /// The config resolves under the home on every platform, and a home with no
    /// value resolves to nothing rather than to a relative path in the working
    /// directory (rule 54).
    #[test]
    fn the_config_resolves_under_the_home_on_every_platform() {
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            aider_config_path(HOME),
            format!("{HOME}{sep}.aider.conf.yml")
        );
        assert!(aider_config_path("").is_empty(), "no home is no target");
        // The same file name on all three platforms (`README.md:10-13`), so the
        // joining is `home_path`'s and not a branch in this module.
        assert!(
            aider_config_path(HOME).ends_with(".aider.conf.yml"),
            "one filename, three platforms"
        );
    }

    /// Every artifact is home-rooted and named: the five layers the docs name,
    /// and no repo-scoped file the sweep cannot resolve.
    #[test]
    fn every_artifact_is_rooted_in_the_home_directory() {
        let adapter = aider(HOME);
        let ids: Vec<&str> = adapter.artifacts.iter().map(|a| a.id).collect();
        assert_eq!(
            ids,
            [
                "config",
                "model-settings",
                "model-metadata",
                "model-cache",
                "credentials"
            ],
            "the five layers the docs name"
        );
        for artifact in &adapter.artifacts {
            assert!(
                artifact.path.starts_with(HOME),
                "{} lives under the home: {}",
                artifact.id,
                artifact.path
            );
            assert!(artifact.gate_installed, "{} is gated on aider", artifact.id);
        }
        // `.aider.input.history`, `.aider.chat.history.md` and
        // `.aider.tags.cache.v{N}` live at the git root or cwd
        // (`behaviours.md:98`), so they are absent by design rather than missed.
        for absent in [".aider.chat.history.md", ".aider.tags.cache.v2"] {
            assert!(
                !adapter
                    .artifacts
                    .iter()
                    .any(|artifact| artifact.path.contains(absent)),
                "{absent} is repo-scoped and out of the home sweep"
            );
        }
    }

    /// A client that preserves no evidence gets a posture that says so: what
    /// stops it is fatal, what only degrades is named, and nothing is claimed to
    /// self-heal.
    #[test]
    fn what_stops_the_client_is_fatal_and_nothing_self_heals() {
        let adapter = aider(HOME);
        assert_eq!(adapter.slug, "aider");
        assert_eq!(adapter.display, "Aider");
        assert!(!adapter.unresearched, "its behaviour is documented");
        // Three documented exit-1 paths reach a corrupt config
        // (`status-codes.md:31-33`), so it stops the client.
        assert_eq!(adapter.fatal, vec![FailureClass::ConfigCorrupt]);
        assert!(
            !adapter
                .degrades_silently
                .contains(&FailureClass::ConfigCorrupt),
            "a corrupt config is not a silent degrader"
        );
        // Aider documents no recovery of its own: no backup, quarantine,
        // rotation or reset, so every class it exhibits is detect-and-report.
        assert!(adapter.self_heals.is_empty());
        for class in [
            FailureClass::CredentialInvalid,
            FailureClass::ProviderEndpointDead,
            FailureClass::ProviderQuotaExhausted,
        ] {
            assert!(
                adapter.degrades_silently.contains(&class),
                "{class} runs without stopping the process"
            );
        }
        // No backup set anywhere: the restore verb would have no source, and
        // the class reports manual instead.
        for artifact in &adapter.artifacts {
            assert!(
                artifact.backups.is_none(),
                "{} declares a backup set the docs never name",
                artifact.id
            );
        }
    }

    /// The credential store is presence-checked, never written: the shape is the
    /// registry's presence-only one and the keys are the ones the docs name.
    #[test]
    fn the_credential_store_is_presence_checked_and_never_written() {
        use crate::recovery::adapters::shape_is_parseable;
        let adapter = aider(HOME);
        let store = adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == "credentials")
            .expect("the oauth-keys store");
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            store.path,
            format!("{HOME}{sep}.aider{sep}oauth-keys.env"),
            "the OAuth device flow's landing file"
        );
        assert_eq!(store.shape, Shape::SecretStore);
        assert!(
            !shape_is_parseable(store.shape),
            "a secret store has no write verb: the tool checks presence only"
        );
        for key in [
            "OPENROUTER_API_KEY",
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "GEMINI_API_KEY",
            "DEEPSEEK_API_KEY",
            "GITHUB_COPILOT_TOKEN",
        ] {
            assert!(
                store.credential_keys.contains(&key),
                "{key} is a channel the docs name"
            );
        }
    }

    /// The `yes:` footgun is the documented config error, and the remedy's own
    /// spelling (`yes-always:`) is not a match.
    #[test]
    fn the_yes_footgun_is_the_documented_config_error() {
        assert!(config_file_says_yes(
            "model: gpt-4o\nyes: always-ask\nweak-model: gpt-4o-mini\n"
        ));
        assert!(config_file_says_yes("yes:"), "the bare key is the gotcha");
        assert!(
            config_file_says_yes("  yes: always-ask"),
            "configargparse flattens the document, so a nested key reaches argparse as the same boolean"
        );
        assert!(
            !config_file_says_yes("yes-always: always-ask"),
            "aider's own remedy is the renamed key"
        );
        assert!(
            !config_file_says_yes("auto-commits: yes"),
            "a value that reads yes is not the key"
        );
        assert!(!config_file_says_yes("model: yes"));
        assert!(!config_file_says_yes("# yes: commented out"));
        assert!(!config_file_says_yes(""));
    }

    /// Every hard block names the exact action and the exact destination, and
    /// ends with the no-change sentence — a bare failure is a defect (rule 51).
    #[test]
    fn every_hard_block_names_the_action_and_the_destination() {
        let config = operator_action(FailureClass::ConfigCorrupt).expect("named");
        assert!(
            config.contains("Please replace 'yes:' with 'yes-always:' in this file."),
            "{config}"
        );
        assert!(config.contains("--config <file>"), "{config}");
        assert!(
            config.contains(".aider.model.settings.yml"),
            "the file aider names in its own error"
        );
        assert!(
            config.contains("No configuration change was made."),
            "{config}"
        );

        let credential = operator_action(FailureClass::CredentialInvalid).expect("named");
        assert!(
            credential.contains("--api-key provider=key"),
            "{credential}"
        );
        assert!(
            credential.contains("<PROVIDER>_API_KEY"),
            "the env-var channel is named, not gestured at"
        );
        assert!(
            credential
                .contains("The API provider is not able to authenticate you. Check your API key."),
            "{credential}"
        );
        assert!(
            credential.contains("No configuration change was made."),
            "{credential}"
        );

        let endpoint = operator_action(FailureClass::ProviderEndpointDead).expect("named");
        assert!(endpoint.contains("--openai-api-base"), "{endpoint}");
        assert!(endpoint.contains("extra_params.api_base"), "{endpoint}");
        assert!(
            endpoint.contains("No configuration change was made and none would help."),
            "{endpoint}"
        );

        let quota = operator_action(FailureClass::ProviderQuotaExhausted).expect("named");
        assert!(
            quota.contains("Insufficient credits with the API provider. Please add credits."),
            "{quota}"
        );
        assert!(quota.contains("billing page"), "{quota}");
        assert!(
            quota.contains("No configuration change was made and none would help."),
            "{quota}"
        );
    }

    /// The two vocabularies, kept apart by a test: a client failure never tells
    /// the operator to buy a subscription, and a provider status is never
    /// described as a crash or a parse.
    #[test]
    fn the_two_vocabularies_are_never_mixed() {
        let config = operator_action(FailureClass::ConfigCorrupt).expect("named");
        assert!(
            !config.contains("quota") && !config.contains("subscription"),
            "a config that will not parse is not an account problem: {config}"
        );
        let credential = operator_action(FailureClass::CredentialInvalid).expect("named");
        assert!(
            !credential.contains("quota") && !credential.contains("subscription"),
            "a key that will not authenticate is not an account problem: {credential}"
        );
        let quota = operator_action(FailureClass::ProviderQuotaExhausted).expect("named");
        assert!(
            !quota.contains("crash") && !quota.contains("parse"),
            "an exhausted balance is the provider's own answer, not a runtime block: {quota}"
        );
        // A class aider does not exhibit falls through to the shared generic arm
        // rather than borrowing a wording from another client.
        assert!(operator_action(FailureClass::LockHeld).is_none());
        assert!(operator_action(FailureClass::PluginMcpBroken).is_none());
    }
}
