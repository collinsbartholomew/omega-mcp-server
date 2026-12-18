//! report.rs — the finding shape, rendered for the CLI, the status file and the
//! MCP surface.
//!
//! One shape, three surfaces: the tool never has two answers for the same
//! question. A finding carries the class, the client, the artifact, the cited
//! doc line, the admitted repairs in order, which are auto and which need the
//! operator's toggle, and what was preserved.

use std::path::Path;

use crate::recovery::adapters::Adapter;
use crate::recovery::registry::{FailureClass, Step};

/// How loudly a report raises a class for one client.
///
/// The default is [`Weight::Reported`], the ordinary detection line the daemon
/// emits on every pass. A class the client hides ([`Adapter::hides_silently`] —
/// it runs on and says nothing, so the tool is its *only* alarm) or that stops
/// the client ([`Adapter::stops_outright`] — the operator meets the wall before
/// the report if the tool is silent) is [`Weight::Raised`]: the operator learns it
/// here or not at all, so the report must not let it pass as an ordinary line.
/// This is the design's "how loudly to shout" made operational
/// (`RECOVERY-REGISTRY-DESIGN.md`: the buckets decide the shouting).
///
/// The two buckets are weighted the *same* because both mean the client will not
/// raise the class itself; they differ only in why, which the adapter's own
/// annotations carry. At least two adapters (librechat, roo-code) name one class
/// in both buckets, so the report must weight a member of either bucket once —
/// `Raised` — rather than rank the two against each other.
///
/// Weight is a reporting decision only. The write path never reads it: an
/// automatic repair is licensed by `Adapter::never_auto` (which reads
/// `self_heals`), by `Artifact::resets_to_empty` and by `Artifact::irreversible`.
/// A `Raised` finding can therefore never license a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    /// The ordinary detection line.
    Reported,
    /// The alarm the client will not raise itself: silent or fatal.
    Raised,
}

impl Weight {
    /// The stable name a report's machine form carries.
    pub fn name(self) -> &'static str {
        match self {
            Weight::Reported => "reported",
            Weight::Raised => "raised",
        }
    }
}

/// The weight one finding carries, decided from the adapter's own buckets.
fn weight_of(adapter: &Adapter, class: FailureClass) -> Weight {
    if adapter.alarms_on(class) {
        Weight::Raised
    } else {
        Weight::Reported
    }
}

/// What the tool found, and what it did about it.
#[derive(Clone, Debug)]
pub struct Finding {
    pub class: FailureClass,
    pub client: String,
    pub artifact: String,
    /// The step the finding describes, or `None` for a detection with no repair.
    pub step: Option<Step>,
    /// What happened, in the operator's words.
    pub detail: String,
    /// The snapshot this finding's repair fell back to, when one was taken.
    pub snapshot: Option<String>,
    /// True when the tool acted without being asked.
    pub automatic: bool,
    /// How loudly the report raises this class for this client. Derived from the
    /// adapter's `degrades_silently` / `fatal` buckets and never a write licence.
    pub weight: Weight,
}

impl Finding {
    /// A detection with a repair that would run.
    pub fn new(
        adapter: &Adapter,
        artifact_id: &str,
        class: FailureClass,
        step: Step,
        detail: String,
    ) -> Self {
        Finding {
            class,
            client: adapter.display.to_string(),
            artifact: artifact_id.to_string(),
            step: Some(step),
            detail,
            snapshot: None,
            automatic: false,
            weight: weight_of(adapter, class),
        }
    }

    /// A repair that ran and verified.
    pub fn repaired(
        adapter: &Adapter,
        artifact_id: &str,
        class: FailureClass,
        snapshot: &Path,
        source: &Path,
    ) -> Self {
        Finding {
            class,
            client: adapter.display.to_string(),
            artifact: artifact_id.to_string(),
            step: Some(Step::ReReadAndReValidate),
            detail: format!("restored from {}", source.display()),
            snapshot: Some(snapshot.display().to_string()),
            automatic: true,
            weight: weight_of(adapter, class),
        }
    }

    /// A detection with no licence to repair, carrying the operator's action.
    pub fn manual(
        adapter: &Adapter,
        artifact_id: &str,
        class: FailureClass,
        action: &str,
        snapshot: &Path,
    ) -> Self {
        Finding {
            class,
            client: adapter.display.to_string(),
            artifact: artifact_id.to_string(),
            step: Some(Step::ReportManual),
            detail: action.to_string(),
            snapshot: Some(snapshot.display().to_string()),
            automatic: false,
            weight: weight_of(adapter, class),
        }
    }

    /// The one line a human reads.
    pub fn line(&self) -> String {
        let step = self
            .step
            .map(|step| step.name())
            .unwrap_or("detected")
            .to_string();
        let base = format!(
            "{client} {class} on {artifact}: {detail} ({step})",
            client = self.client,
            class = self.class,
            artifact = self.artifact,
            detail = self.detail
        );
        match self.weight {
            Weight::Raised => format!(
                "{base} [raised: the client stops on this or hides it silently, so the tool is the only alarm]"
            ),
            Weight::Reported => base,
        }
    }

    /// The line's machine-readable form, so an MCP caller reads the same
    /// finding the CLI prints.
    pub fn json(&self) -> String {
        format!(
            "{{\"class\":\"{}\",\"client\":\"{}\",\"artifact\":\"{}\",\"step\":{},\"detail\":{},\"snapshot\":{},\"automatic\":{},\"weight\":\"{}\"}}",
            self.class.name(),
            self.client,
            self.artifact,
            self.step
                .map(|step| format!("\"{}\"", step.name()))
                .unwrap_or_else(|| "null".to_string()),
            crate::recovery::json_string(&self.detail),
            self.snapshot
                .as_deref()
                .map(crate::recovery::json_string)
                .unwrap_or_else(|| "null".to_string()),
            self.automatic,
            self.weight.name()
        )
    }
}

/// What one run reported, and the counts that go with it.
pub struct Report {
    pub findings: Vec<Finding>,
    pub repaired: usize,
    pub skipped: usize,
    pub failed: Vec<String>,
}

impl Report {
    /// The report's human form.
    pub fn render(&self) -> String {
        let mut out = String::new();
        if self.findings.is_empty() && self.failed.is_empty() {
            out.push_str("nothing to repair\n");
        }
        for finding in &self.findings {
            out.push_str(&finding.line());
            out.push('\n');
        }
        for reason in &self.failed {
            out.push_str(&format!("recovery failed: {reason}\n"));
        }
        out.push_str(&format!(
            "{} repaired, {} skipped\n",
            self.repaired, self.skipped
        ));
        out
    }

    /// The report's machine form.
    pub fn render_json(&self) -> String {
        let findings: Vec<String> = self.findings.iter().map(|f| f.json()).collect();
        format!(
            "{{\"findings\":[{}],\"repaired\":{},\"skipped\":{},\"failed\":[{}]}}",
            findings.join(","),
            self.repaired,
            self.skipped,
            self.failed
                .iter()
                .map(|reason| crate::recovery::json_string(reason))
                .collect::<Vec<_>>()
                .join(",")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter() -> Adapter {
        crate::recovery::adapters::chatbox("/home/omega")
    }

    /// The same finding reads the same in both forms, so a CLI caller and an
    /// MCP caller never get two answers for one question.
    #[test]
    fn the_finding_reads_the_same_in_both_forms() {
        let finding = Finding::new(
            &adapter(),
            "config",
            FailureClass::ConfigCorrupt,
            Step::Snapshot,
            "would restore the newest valid backup".to_string(),
        );
        let line = finding.line();
        let json = finding.json();
        assert!(line.contains("Chatbox"), "{line}");
        assert!(line.contains("CONFIG-CORRUPT"), "{line}");
        assert!(line.contains("snapshot"), "{line}");
        assert!(json.contains("\"class\":\"CONFIG-CORRUPT\""), "{json}");
        assert!(json.contains("\"client\":\"Chatbox\""), "{json}");
        assert!(json.contains("\"step\":\"snapshot\""), "{json}");
    }

    /// A repair that ran says so, and names the snapshot it fell back to.
    #[test]
    fn a_repaired_finding_says_it_was_automatic() {
        let finding = Finding::repaired(
            &adapter(),
            "config",
            FailureClass::ConfigCorrupt,
            Path::new("/tmp/.omega-recovery/config.json-100"),
            Path::new("/tmp/config-backup-2.json"),
        );
        assert!(finding.automatic, "the tool acted without being asked");
        assert!(finding.snapshot.is_some(), "the rollback point is named");
        assert!(
            finding.line().contains("restored from"),
            "{}",
            finding.line()
        );
    }

    /// A manual finding carries the operator's action and the rollback point,
    /// and never claims to have acted.
    #[test]
    fn a_manual_finding_says_what_the_operator_must_do() {
        let finding = Finding::manual(
            &adapter(),
            "config",
            FailureClass::ConfigCorrupt,
            "no valid backup exists, so nothing was written",
            Path::new("/tmp/.omega-recovery/config.json-100"),
        );
        assert!(!finding.automatic, "the tool did not act");
        assert!(
            finding.line().contains("no valid backup exists"),
            "{}",
            finding.line()
        );
    }

    /// An empty run says so rather than rendering nothing.
    #[test]
    fn an_empty_report_says_nothing_needs_repairing() {
        let report = Report {
            findings: vec![],
            repaired: 0,
            skipped: 0,
            failed: vec![],
        };
        assert!(
            report.render().contains("nothing to repair"),
            "{}",
            report.render()
        );
        assert!(report.render_json().contains("\"findings\":[]"));
    }

    /// A class the client hides is raised as an alarm, in both forms, because the
    /// client will not raise it: for a silent degrader the detection is the whole
    /// value of the tool (design §2). Removing `degrades_silently` drops the
    /// weight to `Reported` and fails this test.
    #[test]
    fn a_class_the_client_hides_silently_is_raised() {
        // Chatbox hides PROVIDER-ENDPOINT-DEAD and names nothing in `fatal`, so
        // this finding isolates the `degrades_silently` field alone.
        let chatbox = crate::recovery::adapters::chatbox("/home/omega");
        let finding = Finding::new(
            &chatbox,
            "config",
            FailureClass::ProviderEndpointDead,
            Step::ReportManual,
            "a provider in the config names an endpoint that is gone".to_string(),
        );
        assert_eq!(
            finding.weight,
            Weight::Raised,
            "the silent degrader is an alarm, not an ordinary line"
        );
        assert!(finding.line().contains("raised"), "{}", finding.line());
        assert!(
            finding.json().contains("\"weight\":\"raised\""),
            "{}",
            finding.json()
        );
        // The class the same client self-heals is NOT raised: the weight tracks
        // the bucket, not the client, so an unrelated class stays Reported.
        let healed = Finding::new(
            &chatbox,
            "config",
            FailureClass::ConfigCorrupt,
            Step::ReportManual,
            "chatbox restores this itself".to_string(),
        );
        assert_eq!(
            healed.weight,
            Weight::Reported,
            "chatbox self-heals CONFIG-CORRUPT; it is in neither alarm bucket"
        );
    }

    /// A class that stops the client is raised, and with the *same* weight as a
    /// silent one — the operator meets the wall before the report if the tool is
    /// silent, exactly as a hidden class is met. Removing `fatal` drops the
    /// weight to `Reported` and fails this test.
    #[test]
    fn a_fatal_class_is_raised_at_the_same_weight() {
        // Crush's `fatal` is exactly {CONFIG-CORRUPT} and CONFIG-CORRUPT is in no
        // other crush bucket, so this finding isolates the `fatal` field.
        let crush = crate::recovery::adapters::crush("/home/omega");
        let fatal = Finding::new(
            &crush,
            "config",
            FailureClass::ConfigCorrupt,
            Step::ReportManual,
            "a config that will not parse stops the client".to_string(),
        );
        assert_eq!(fatal.weight, Weight::Raised, "a fatal class is raised");
        let chatbox = crate::recovery::adapters::chatbox("/home/omega");
        let silent = Finding::new(
            &chatbox,
            "config",
            FailureClass::ProviderEndpointDead,
            Step::ReportManual,
            "a dead endpoint the client hides".to_string(),
        );
        assert_eq!(
            fatal.weight, silent.weight,
            "fatal and silent carry the same weight; the report does not rank one alarm above the other"
        );
        // A class in neither crush bucket stays Reported, proving the raise is
        // driven by the field, not applied to every class.
        let plain = Finding::new(
            &crush,
            "config",
            FailureClass::StaleBackup,
            Step::ReportManual,
            "not bucketed for this client".to_string(),
        );
        assert_eq!(plain.weight, Weight::Reported);
    }

    /// A class a client names in *both* buckets (librechat names CONFIG-CORRUPT as
    /// fatal in one artifact and a silent degrader in another) is weighted once —
    /// `Raised` — not ranked twice. This pins the collapsing the adapter-level
    /// buckets cannot express on their own.
    #[test]
    fn a_class_named_in_both_buckets_is_weighted_once() {
        let librechat = crate::recovery::adapters::librechat::librechat("");
        assert!(librechat.hides_silently(FailureClass::ConfigCorrupt));
        assert!(librechat.stops_outright(FailureClass::ConfigCorrupt));
        let finding = Finding::new(
            &librechat,
            "config",
            FailureClass::ConfigCorrupt,
            Step::ReportManual,
            "fatal at startup, silent on a partial source".to_string(),
        );
        assert_eq!(
            finding.weight,
            Weight::Raised,
            "both buckets mean the same to a report: the client will not raise it"
        );
    }

    /// The trap, pinned: an alarm weight is a *reporting* decision and never a
    /// write licence. A raised finding does not make `never_auto` answer false,
    /// so wiring the buckets cannot let a sweep repair a class it could not
    /// before.
    #[test]
    fn a_raised_finding_is_never_a_write_licence() {
        let crush = crate::recovery::adapters::crush("/home/omega");
        // Crush raises CONFIG-CORRUPT as fatal ...
        assert!(crush.alarms_on(FailureClass::ConfigCorrupt));
        // ... yet it is still refused as an automatic repair: crush self-heals
        // only SESSION-DB-CORRUPT, so CONFIG-CORRUPT is never automatic for it,
        // whatever weight the report gave it.
        assert!(
            crush.never_auto(FailureClass::ConfigCorrupt),
            "the alarm is not an auto-repair licence"
        );
        // Chatbox hides PROVIDER-ENDPOINT-DEAD (raised) and self-heals nothing of
        // it, so the write path refuses it too.
        let chatbox = crate::recovery::adapters::chatbox("/home/omega");
        assert!(chatbox.alarms_on(FailureClass::ProviderEndpointDead));
        assert!(chatbox.never_auto(FailureClass::ProviderEndpointDead));
    }
}
