//! librechat.rs — LibreChat: project-scoped YAML, a service-held database,
//! and two failure vocabularies that must stay separate.
//!
//! LibreChat is a self-hosted web server. Its configuration is
//! `<project-root>/librechat.yaml`, not a file below the user's home
//! (`librechat/README.md:10-15`). A home-relative path would therefore be a
//! guess, and a relative path could resolve in the daemon's working directory.
//! The default artifacts consequently carry no path; an explicit project root
//! is required before file detection or repair can run.
//!
//! The client's own recovery is not a repair licence. Missing or unparseable
//! YAML logs at info level and boots on defaults, silently dropping custom
//! endpoints. Strict-schema rejection instead logs the Zod issues and exits 1
//! unless `CONFIG_BYPASS_VALIDATION=true`; reload refuses a bad config and keeps
//! the old one (`librechat/status-codes.md:17-21`). Thus `CONFIG-CORRUPT` is both
//! a fatal startup case and a silent degradation, never a self-heal.
//!
//! The deployment database is first-class, irreversible operator state. The
//! corpus names neither a database file nor an integrity-check interface, so it
//! is declared as an opaque, report-only store: no SQLite assumption, no rebuild,
//! no deletion, and no automatic migration. Any database repair stays
//! user-toggled (rule 52).
//!
//! Software statuses are LibreChat's own exits, reload failures, limiters, and
//! outbound errors. Provider statuses arrive through `endpoints.custom[]` and
//! are relayed verbatim (`librechat/messages.md:46-47`). A LibreChat limiter 429
//! is server pacing; an upstream 401/402/spend-cap 429 is an account condition.
//! Neither may be reported as the other's failure family.

use crate::recovery::adapters::{Adapter, Artifact, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// Build LibreChat's declarative record without inventing a deployment root.
pub fn librechat(home: &str) -> Adapter {
    // `home` is not LibreChat's project root; using it would target a file the
    // client does not read. The uniform registry signature is retained.
    let _ = home;
    Adapter {
        slug: "librechat",
        display: "LibreChat",
        artifacts: vec![
            Artifact {
                // `CONFIG_PATH` may instead name a remote HTTP(S) document.
                // YAML is declared honestly: this registry does not parse it,
                // so no restore or reset verb can reach the deployment file.
                id: "config",
                path: String::new(),
                shape: Shape::Yaml,
                gate_installed: false,
                credential_keys: &["apiKey"],
                mcp_entry_key: Some("mcpServers"),
                relocation_vars: &["CONFIG_PATH"],
                // The default is project-scoped, not a home-relative root.
                default_roots: &[],
                ..Artifact::bare()
            },
            Artifact {
                // `api/config/paths.js` fixes tool discovery at this JSON
                // manifest, also below the deployment root (behaviours.md:30).
                id: "plugin-manifest",
                path: String::new(),
                shape: Shape::Json,
                gate_installed: false,
                ..Artifact::bare()
            },
            Artifact {
                // Service-held state, not a SQLite file. `SecretStore` gives
                // the only honest ceiling today: report presence, never write.
                id: "deployment-db",
                path: String::new(),
                shape: Shape::SecretStore,
                gate_installed: false,
                ..Artifact::bare()
            },
        ],
        self_heals: vec![],
        fatal: vec![FailureClass::ConfigCorrupt],
        degrades_silently: vec![
            // A source failure boots on defaults; a live reload keeps old config.
            FailureClass::ConfigCorrupt,
            FailureClass::PartialWrite,
            FailureClass::PluginMcpBroken,
            FailureClass::PathRelocated,
            // Named for operator reporting only; no database detector is claimed.
            FailureClass::SessionDbCorrupt,
        ],
        unresearched: false,
    }
}

/// Resolve the documented config only when a caller supplies a deployment root.
/// An empty root is no target, never a path in the daemon's working directory.
pub fn librechat_config_path(project_root: &str) -> String {
    home_path(project_root, "librechat.yaml")
}

/// Resolve the tool manifest named by `api/config/paths.js` (behaviours.md:30).
pub fn librechat_plugin_manifest_path(project_root: &str) -> String {
    home_path(project_root, "app/clients/tools/manifest.json")
}

/// Classes with no documented LibreChat evidence or detector input, each with
/// the reason it is not borrowed merely to fill the registry.
pub const CLASSES_NOT_EXHIBITED: &[(FailureClass, &str)] = &[
    (
        FailureClass::SchemaDrift,
        "legacy stt/tts keys reach strict-schema rejection; no version or migration marker is documented",
    ),
    (
        FailureClass::StateLoss,
        "session persistence and retention semantics are explicitly not established",
    ),
    (
        FailureClass::StaleBackup,
        "no client backup, quarantine, or rotation set is documented",
    ),
    (
        FailureClass::LockHeld,
        "limiter and queue state is process/Redis-held; no file lock is documented",
    ),
    (
        FailureClass::TrustApprovalLoss,
        "no trust fingerprint or approval-restoration store is documented",
    ),
    (
        FailureClass::EnvConfigInvalid,
        "environment tunables exist, but no malformed-value coercion is documented",
    ),
];

/// The operator's route out, with the destination named rather than a bare
/// failure. Provider remedies stay on the upstream account; software remedies
/// stay in the LibreChat deployment.
pub fn operator_action(class: FailureClass) -> &'static str {
    match class {
        FailureClass::ConfigCorrupt | FailureClass::PartialWrite => {
            "Edit the reported key in <project-root>/librechat.yaml (or the CONFIG_PATH target), following https://www.librechat.ai/docs/configuration/librechat_yaml. No configuration change was made."
        }
        FailureClass::SessionDbCorrupt => {
            "Use the deployment database's own administration and backup/restore tooling; keep any repair user-toggled. No database state was read, written, rebuilt, or deleted."
        }
        FailureClass::PluginMcpBroken => {
            "Repair the named command or URL under mcpServers in <project-root>/librechat.yaml; do not delete the registration as a shortcut. No configuration change was made."
        }
        FailureClass::PathRelocated => {
            "Set CONFIG_PATH to the intended local file or reachable HTTP(S) URL and restart LibreChat deliberately; a remote fetch has a 10-second budget. No configuration change was made."
        }
        FailureClass::CredentialInvalid => {
            "Reissue the key in the upstream provider's account console, then update endpoints.custom[].apiKey in librechat.yaml. No credential was written."
        }
        FailureClass::ProviderQuotaExhausted => {
            "In the upstream provider's billing or plan console, enable billing, raise the spend limit, or wait for its documented reset. Do not rotate accounts automatically or attempt a client repair."
        }
        FailureClass::ProviderEndpointDead => {
            "Check the upstream provider's status and its API documentation, then correct endpoints.custom[].baseURL in librechat.yaml if the endpoint moved. No configuration change was made."
        }
        _ => {
            "Read the named LibreChat server error and use https://www.librechat.ai/docs/configuration/librechat_yaml or the relevant upstream provider's status documentation. No configuration change was made."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_names_the_config_manifest_and_operator_database() {
        let adapter = librechat("/nonexistent-home");
        assert_eq!(adapter.slug, "librechat");
        assert_eq!(adapter.artifacts.len(), 3);
        assert!(adapter.self_heals.is_empty());
        assert!(adapter.fatal.contains(&FailureClass::ConfigCorrupt));

        let config = &adapter.artifacts[0];
        assert_eq!(config.id, "config");
        assert_eq!(config.shape, Shape::Yaml);
        assert_eq!(config.credential_keys, &["apiKey"]);
        assert_eq!(config.relocation_vars, &["CONFIG_PATH"]);
        let database = &adapter.artifacts[2];
        assert_eq!(database.id, "deployment-db");
        assert_eq!(database.shape, Shape::SecretStore);
        assert!(adapter.artifacts.iter().all(|a| a.path.is_empty()));
        assert!(adapter.artifacts.iter().all(|a| a.backups.is_none()));
    }

    #[test]
    fn project_paths_require_an_explicit_root() {
        let separator = std::path::MAIN_SEPARATOR;
        assert_eq!(
            librechat_config_path("/nonexistent-home"),
            format!("/nonexistent-home{separator}librechat.yaml")
        );
        assert_eq!(
            librechat_plugin_manifest_path("/nonexistent-home"),
            format!(
                "/nonexistent-home{separator}app{separator}clients{separator}tools{separator}manifest.json"
            )
        );
        assert!(librechat_config_path("").is_empty());
        assert!(librechat_plugin_manifest_path("").is_empty());
    }

    #[test]
    fn classes_without_evidence_are_not_claimed() {
        let adapter = librechat("/nonexistent-home");
        for (class, reason) in CLASSES_NOT_EXHIBITED {
            assert!(reason.len() > 40, "{class}: name the evidence gap");
            assert!(!adapter.self_heals.contains(class), "{class}");
            assert!(!adapter.fatal.contains(class), "{class}");
            assert!(!adapter.degrades_silently.contains(class), "{class}");
        }
        for artifact in &adapter.artifacts {
            assert!(artifact.schema.is_none());
            assert!(artifact.retention_days.is_none());
            assert!(artifact.lock_name.is_none());
            assert!(artifact.trust_fingerprint_key.is_none());
            assert!(artifact.env_rows.is_empty());
        }
    }

    #[test]
    fn the_runner_never_rewrites_yaml_it_cannot_parse() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().to_string_lossy().into_owned();
        let adapter = librechat(&root);
        let mut artifact = adapter.artifacts[0].clone();
        artifact.path = librechat_config_path(&root);
        let broken = "endpoints:\n  custom: [\n";
        std::fs::write(&artifact.path, broken).unwrap();
        let logger = omega_logging::Logger::new(omega_logging::Level::Info, |_line: &str| {});
        let outcome = crate::recovery::runner::repair(
            &adapter,
            &artifact,
            false,
            crate::files::PASS_LOCK_WAIT,
            &logger,
        );
        assert_eq!(outcome.skipped, 1);
        assert_eq!(outcome.repaired, 0);
        assert!(outcome.findings.is_empty());
        assert_eq!(std::fs::read_to_string(&artifact.path).unwrap(), broken);
    }

    #[test]
    fn config_relocation_is_detected_without_a_guessed_path() {
        let adapter = librechat("/nonexistent-home");
        let config = &adapter.artifacts[0];
        let probe = crate::recovery::classify::Probe {
            env: vec![(
                "CONFIG_PATH".to_string(),
                "https://config.example.invalid/librechat.yaml".to_string(),
            )],
            ..crate::recovery::classify::Probe::bare()
        };
        assert_eq!(
            crate::recovery::classify::classify_with(config, "/nonexistent-home", &probe),
            Some(FailureClass::PathRelocated)
        );
        assert_eq!(
            crate::recovery::classify::classify_with(
                config,
                "/nonexistent-home",
                &crate::recovery::classify::Probe::bare(),
            ),
            None
        );
    }

    #[test]
    fn operator_routes_keep_provider_and_software_remedies_apart() {
        let software = operator_action(FailureClass::ConfigCorrupt);
        assert!(software.contains("librechat.yaml"));
        assert!(!software.contains("billing"));
        let provider = operator_action(FailureClass::ProviderQuotaExhausted);
        assert!(provider.contains("billing"));
        assert!(provider.contains("spend limit"));
        assert!(!provider.contains("corrupt"));
        assert!(operator_action(FailureClass::SessionDbCorrupt).contains("user-toggled"));
    }

    #[test]
    fn the_adapter_is_registered() {
        assert!(
            crate::recovery::adapters::all("/nonexistent-home")
                .iter()
                .any(|adapter| adapter.slug == "librechat")
        );
    }
}
