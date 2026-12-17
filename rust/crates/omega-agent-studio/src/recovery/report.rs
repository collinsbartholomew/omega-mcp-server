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
        }
    }

    /// The one line a human reads.
    pub fn line(&self) -> String {
        let step = self
            .step
            .map(|step| step.name())
            .unwrap_or("detected")
            .to_string();
        format!(
            "{client} {class} on {artifact}: {detail} ({step})",
            client = self.client,
            class = self.class,
            artifact = self.artifact,
            detail = self.detail
        )
    }

    /// The line's machine-readable form, so an MCP caller reads the same
    /// finding the CLI prints.
    pub fn json(&self) -> String {
        format!(
            "{{\"class\":\"{}\",\"client\":\"{}\",\"artifact\":\"{}\",\"step\":{},\"detail\":{},\"snapshot\":{},\"automatic\":{}}}",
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
            self.automatic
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
}
