//! registry.rs — the failure classes and their verbs.
//!
//! The registry is keyed **by class, not by client**, and the class carries
//! the verb: what differs per client is the path, the shape and the tolerance,
//! never the repair shape. That is why five clients with five incompatible
//! documented recoveries (goose destroys the evidence, Void resets silently,
//! cline reads a corrupt file as empty, qwen-code preserves before it acts,
//! claude-code quarantines with a timestamp) still reduce to one ordered
//! repair here, and why the adapter only answers *where, what shape, whose
//! backups, and how loudly to shout*.
//!
//! Contract: `rust/verify/research/RECOVERY-REGISTRY-DESIGN.md`.

use std::fmt;

/// A failure the registry can detect.
///
/// All fourteen variants carry a detector, so all fourteen reach a report. Only
/// three carry a verb — the design's §4 automatic licences — and a variant
/// without one is a promise rather than an implementation, which is why
/// [`FailureClass::has_verb`] exists as the guard that keeps the eleven
/// detect-and-report classes from reading as eleven implemented ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureClass {
    /// The artifact exists and its parse under the adapter's declared shape
    /// fails, or it parses but the top level is not the shape the adapter
    /// declares.
    ConfigCorrupt,
    /// Parse fails with an unexpected-EOF, or a staging file matching the
    /// client's own temp pattern sits beside the artifact.
    PartialWrite,
    /// Parses, but a version marker is stale, a legacy key shape is present, or
    /// a one-time migration marker is absent or present-but-failed.
    SchemaDrift,
    /// A session or history file the client documents as deletable-by-policy is
    /// absent, or a documented one-way state is missing.
    StateLoss,
    /// A SQLite (or OPFS/DB-store equivalent) exists and its header is wrong,
    /// an integrity check reports errors, it is locked, or the client's own
    /// taxonomy names a data-inconsistency code.
    SessionDbCorrupt,
    /// The credential artifact is present but empty or undecryptable, the
    /// client's own keychain read returned null/error, or a recorded
    /// 401/403/auth-denial exists.
    CredentialInvalid,
    /// Backup or quarantine files exist that the client's own retention
    /// condemns, or that are a single generation a newer write may have
    /// overwritten.
    StaleBackup,
    /// An MCP registration whose stdio command is not resolvable, whose remote
    /// URL is unparseable, or which the client reports failed or blocked.
    PluginMcpBroken,
    /// A lock file or advisory lock exists and the holder is not alive.
    LockHeld,
    /// The trust artifact is missing, or the fingerprint it binds no longer
    /// matches the transport config.
    TrustApprovalLoss,
    /// A provider named in the artifact appears in the offline dead-provider
    /// registry.
    ProviderEndpointDead,
    /// An env-only value is malformed for its documented type, or is silently
    /// coerced to a default, or silently ignored.
    EnvConfigInvalid,
    /// A recorded provider response classifies as quota or billing exhaustion
    /// rather than throttle or credential.
    ProviderQuotaExhausted,
    /// An env var or setting relocates the client's entire state tree, so every
    /// other artifact now lives somewhere else.
    PathRelocated,
}

impl FailureClass {
    /// The class's stable name, which is what a report and an operator's
    /// `--class` flag both use.
    pub fn name(self) -> &'static str {
        match self {
            FailureClass::ConfigCorrupt => "CONFIG-CORRUPT",
            FailureClass::PartialWrite => "PARTIAL-WRITE",
            FailureClass::SchemaDrift => "SCHEMA-DRIFT",
            FailureClass::StateLoss => "STATE-LOSS",
            FailureClass::SessionDbCorrupt => "SESSION-DB-CORRUPT",
            FailureClass::CredentialInvalid => "CREDENTIAL-INVALID",
            FailureClass::StaleBackup => "STALE-BACKUP",
            FailureClass::PluginMcpBroken => "PLUGIN-MCP-BROKEN",
            FailureClass::LockHeld => "LOCK-HELD",
            FailureClass::TrustApprovalLoss => "TRUST-APPROVAL-LOSS",
            FailureClass::ProviderEndpointDead => "PROVIDER-ENDPOINT-DEAD",
            FailureClass::EnvConfigInvalid => "ENV-CONFIG-INVALID",
            FailureClass::ProviderQuotaExhausted => "PROVIDER-QUOTA-EXHAUSTED",
            FailureClass::PathRelocated => "PATH-RELOCATED",
        }
    }

    /// Whether the class carries a verb today.
    ///
    /// Three classes do, and they are the design's §4 automatic licences:
    /// `CONFIG-CORRUPT` (restore newest-first from the client's own quarantine),
    /// `STALE-BACKUP` (prune what the client's own retention condemns) and
    /// `SESSION-DB-CORRUPT` (a compare-and-swap row repair of crush.db content).
    /// Everything else is detect-and-report, which is the design's majority
    /// posture: a variant without a verb is a promise rather than an
    /// implementation, so this is the guard that keeps the eleven declared
    /// classes from reading as eleven implemented ones.
    pub fn has_verb(self) -> bool {
        matches!(
            self,
            FailureClass::ConfigCorrupt
                | FailureClass::StaleBackup
                | FailureClass::SessionDbCorrupt
        )
    }

    /// The one-line description an operator reads beside the class name.
    pub fn summary(self) -> &'static str {
        match self {
            FailureClass::ConfigCorrupt => {
                "the config file does not parse, or its top level is not the shape it should be"
            }
            FailureClass::PartialWrite => "the file is truncated, or a staging temp sits beside it",
            FailureClass::SchemaDrift => "it parses, but a version or migration marker is stale",
            FailureClass::StateLoss => {
                "a session or history file fell out of the client's own window"
            }
            FailureClass::SessionDbCorrupt => {
                "the session database is malformed, inconsistent or locked"
            }
            FailureClass::CredentialInvalid => {
                "the credential artifact is empty, undecryptable or denied"
            }
            FailureClass::StaleBackup => "backups exist that the client's own retention condemns",
            FailureClass::PluginMcpBroken => "an MCP registration points at something absent",
            FailureClass::LockHeld => "a lock is held by a process that is no longer alive",
            FailureClass::TrustApprovalLoss => "a trust or approval the client requires is missing",
            FailureClass::ProviderEndpointDead => {
                "a provider in the config names an endpoint that is gone"
            }
            FailureClass::EnvConfigInvalid => "an env-only value is malformed or silently coerced",
            FailureClass::ProviderQuotaExhausted => {
                "the account's quota or balance is exhausted; this is the operator's to clear"
            }
            FailureClass::PathRelocated => {
                "a relocation variable moved the client's whole state tree"
            }
        }
    }
}

impl fmt::Display for FailureClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What a class may do about a finding without the operator asking.
///
/// The licence is the client's own documented behaviour, never the tool's
/// cleverness: a class is `Auto` only where the client already performs the
/// exact operation and preserves the evidence (design §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Posture {
    /// The daemon finds this on every pass and says so. This is the default,
    /// and for the silent degraders the detection is the whole value.
    Report,
    /// The daemon may act without asking, within the bound the class names.
    Auto,
}

/// One step of a class's repair, in the order it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Copy the artifact into the tool's quarantine before anything else.
    Snapshot,
    /// Refuse when a live writer holds the artifact.
    LockCheck,
    /// Enumerate the client's own backups newest-first and restore the first
    /// that passes parse plus the adapter's shape check.
    RestoreNewestFirst,
    /// Rewrite to the client's own default when the client does the same.
    ResetToDefault,
    /// Read the artifact back from disk and parse it plus the shape check.
    ReReadAndReValidate,
    /// Prune what the client's own retention condemns, in the client's own
    /// directory, under the client's own deletion-safety trio.
    PruneUnderClientRule,
    /// Repair session-DB content through a compare-and-swap UPDATE, so a live
    /// session's newer write always wins.
    RowCompareAndSwap,
    /// Report what could not be repaired, with the client's own prescribed
    /// manual repair.
    ReportManual,
}

impl Step {
    /// The verb as a report shows it.
    pub fn name(self) -> &'static str {
        match self {
            Step::Snapshot => "snapshot",
            Step::LockCheck => "lock-check",
            Step::RestoreNewestFirst => "restore-newest-first",
            Step::ResetToDefault => "reset-to-default",
            Step::PruneUnderClientRule => "prune-under-client-rule",
            Step::RowCompareAndSwap => "row-compare-and-swap",
            Step::ReReadAndReValidate => "re-read-and-re-validate",
            Step::ReportManual => "report-manual",
        }
    }
}

/// The ordered repair a class admits, with the posture that governs it.
#[derive(Clone, Debug)]
pub struct Verb {
    pub class: FailureClass,
    pub posture: Posture,
    pub steps: Vec<Step>,
}

/// The registry's entries: the classes that carry a verb today, and the ordered
/// repair each admits.
///
/// Three classes do, and they are exactly the design's §4 automatic licences:
/// `CONFIG-CORRUPT` (restore newest-first from the client's own quarantine),
/// `STALE-BACKUP` (prune what the client's own retention condemns) and
/// `SESSION-DB-CORRUPT` (a compare-and-swap row repair of crush.db content).
/// The other eleven are declared on [`FailureClass`] and reach a report — a
/// variant without a verb is a promise, not an implementation.
///
/// Every verb opens with [`Step::Snapshot`] and closes with
/// [`Step::ReReadAndReValidate`] before [`Step::ReportManual`]. Those two are
/// the evidence invariant, not per-class options: they are never dropped from a
/// `Vec<Step>` to make a repair easier.
pub fn verbs() -> Vec<Verb> {
    vec![
        Verb {
            class: FailureClass::ConfigCorrupt,
            // The restore-from-quarantine subset is licensed; reset-to-default
            // is not, and only runs where the client itself does it. Everything
            // else in the class is detect-and-report.
            posture: Posture::Auto,
            steps: vec![
                Step::Snapshot,
                Step::LockCheck,
                Step::RestoreNewestFirst,
                Step::ResetToDefault,
                Step::ReReadAndReValidate,
                Step::ReportManual,
            ],
        },
        Verb {
            class: FailureClass::StaleBackup,
            // Chatbox's own rotation is the licence: latest-per-hour
            // today/yesterday, latest-per-day for 30 days, deleted beyond, with
            // the deletion-safety trio. No RestoreNewestFirst — pruning a
            // condemned tail never reads a backup as current — and no lock step,
            // because a delete of an aged sibling takes no read-modify-write.
            posture: Posture::Auto,
            steps: vec![
                Step::Snapshot,
                Step::PruneUnderClientRule,
                Step::ReReadAndReValidate,
                Step::ReportManual,
            ],
        },
        Verb {
            class: FailureClass::SessionDbCorrupt,
            // Crush's own fixer is the licence: content that makes a provider
            // reject the request, written through a compare-and-swap UPDATE so a
            // live session is never reverted. Oversized databases are skipped by
            // the bound the step carries, and no file is ever rebuilt.
            posture: Posture::Auto,
            steps: vec![
                Step::Snapshot,
                Step::RowCompareAndSwap,
                Step::ReReadAndReValidate,
                Step::ReportManual,
            ],
        },
    ]
}

/// The verb a class carries, or `None` when the class is detect-and-report.
///
/// The runner reads the verb from here rather than naming a class in a branch:
/// a class that is not in the registry's table has no verb, and a finding
/// without a verb still reports.
pub fn verb_of(class: FailureClass) -> Option<Verb> {
    verbs().into_iter().find(|verb| verb.class == class)
}

/// Whether the daemon may act on this class without the operator asking.
///
/// A detect-only class answers `false`, which is what keeps the eleven
/// report-only classes from ever being repaired by a sweep.
pub fn is_automatic(class: FailureClass) -> bool {
    verb_of(class).is_some_and(|verb| verb.posture == Posture::Auto)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names an operator and a `--class` flag both use are stable, and
    /// every class has one.
    #[test]
    fn every_class_names_itself() {
        let all = [
            FailureClass::ConfigCorrupt,
            FailureClass::PartialWrite,
            FailureClass::SchemaDrift,
            FailureClass::StateLoss,
            FailureClass::SessionDbCorrupt,
            FailureClass::CredentialInvalid,
            FailureClass::StaleBackup,
            FailureClass::PluginMcpBroken,
            FailureClass::LockHeld,
            FailureClass::TrustApprovalLoss,
            FailureClass::ProviderEndpointDead,
            FailureClass::EnvConfigInvalid,
            FailureClass::ProviderQuotaExhausted,
            FailureClass::PathRelocated,
        ];
        assert_eq!(all.len(), 14, "the design's fourteen classes");
        for class in all {
            assert!(!class.name().is_empty(), "{class} has a name");
            assert!(!class.summary().is_empty(), "{class} has a summary");
        }
        assert_eq!(
            FailureClass::ConfigCorrupt.name(),
            "CONFIG-CORRUPT",
            "the name a report and a flag both use"
        );
        assert_eq!(
            FailureClass::ProviderQuotaExhausted.name(),
            "PROVIDER-QUOTA-EXHAUSTED",
            "the operator's named manual case"
        );
    }

    /// A class without a verb must not claim one: `has_verb` is the guard that
    /// keeps eleven declared classes from reading as eleven implemented ones,
    /// and it is the same guard that lets the executor refuse a step the class
    /// does not license.
    #[test]
    fn only_the_classes_with_a_verb_claim_one() {
        assert!(FailureClass::ConfigCorrupt.has_verb());
        assert!(
            FailureClass::StaleBackup.has_verb(),
            "the second automatic licence"
        );
        assert!(
            FailureClass::SessionDbCorrupt.has_verb(),
            "the third automatic licence"
        );
        assert!(is_automatic(FailureClass::StaleBackup));
        assert!(!FailureClass::PartialWrite.has_verb());
        assert!(!FailureClass::SchemaDrift.has_verb());
        assert!(!FailureClass::StateLoss.has_verb());
        assert!(!FailureClass::CredentialInvalid.has_verb());
        assert!(!FailureClass::PluginMcpBroken.has_verb());
        assert!(!FailureClass::LockHeld.has_verb());
        assert!(!FailureClass::TrustApprovalLoss.has_verb());
        assert!(!FailureClass::ProviderEndpointDead.has_verb());
        assert!(!FailureClass::EnvConfigInvalid.has_verb());
        assert!(!FailureClass::ProviderQuotaExhausted.has_verb());
        assert!(!FailureClass::PathRelocated.has_verb());
    }

    /// The registry admits exactly three verbs, and each one's ordered steps
    /// are the design's: snapshot first, re-validate last.
    #[test]
    fn the_registry_admits_three_verbs_in_order() {
        let verbs = verbs();
        assert_eq!(
            verbs.len(),
            3,
            "three classes are implemented: CONFIG-CORRUPT, STALE-BACKUP and crush.db"
        );
        for verb in &verbs {
            assert_eq!(
                verb.steps.first(),
                Some(&Step::Snapshot),
                "{} opens with the snapshot, which is what makes everything after it reversible",
                verb.class
            );
            assert_eq!(
                verb.steps.last(),
                Some(&Step::ReportManual),
                "{} still reports what to do by hand when the repair cannot complete",
                verb.class
            );
            assert!(
                verb.steps.contains(&Step::ReReadAndReValidate),
                "{} re-reads and re-validates before it reports",
                verb.class
            );
            assert!(
                verb.steps
                    .iter()
                    .position(|step| *step == Step::ReReadAndReValidate)
                    < verb
                        .steps
                        .iter()
                        .position(|step| *step == Step::ReportManual),
                "{}: the post-condition runs before the manual report",
                verb.class
            );
        }
        let config = verb_of(FailureClass::ConfigCorrupt).expect("the template verb");
        assert_eq!(config.posture, Posture::Auto);
        assert_eq!(config.steps.len(), 6, "the CONFIG-CORRUPT template");
        assert_eq!(
            config.steps[2],
            Step::RestoreNewestFirst,
            "the restore is the licensed subset's third step"
        );
        let stale = verb_of(FailureClass::StaleBackup).expect("the second licence");
        assert_eq!(
            stale.steps.len(),
            4,
            "a prune has no restore and no lock step"
        );
        assert_eq!(stale.steps[1], Step::PruneUnderClientRule);
        let db = verb_of(FailureClass::SessionDbCorrupt).expect("the third licence");
        assert_eq!(
            db.steps.len(),
            4,
            "a row repair has no restore and no lock step"
        );
        assert_eq!(db.steps[1], Step::RowCompareAndSwap);
        assert!(
            verb_of(FailureClass::SchemaDrift).is_none(),
            "a detect-only class has no verb, so the executor can never run one"
        );
        assert!(is_automatic(FailureClass::ConfigCorrupt));
        assert!(!is_automatic(FailureClass::SchemaDrift));
    }
}
