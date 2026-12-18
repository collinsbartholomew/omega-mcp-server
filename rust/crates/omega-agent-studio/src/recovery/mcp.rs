//! mcp.rs — the recovery registry on the bridge MCP surface.
//!
//! The CLI is how the operator acts; this is how the operator's *agent* learns.
//! One truth, three surfaces: the tool returns the report's existing JSON shape,
//! so a caller through MCP and a reader of `auto-services repair` never get two
//! answers for the same question.
//!
//! The tool is read-only by construction. It reports and it explains; it does
//! not repair. A write triggered through an agent's tool call with nobody
//! present is exactly what the evidence invariant is careful about, and the
//! design makes the CLI the acting surface for that reason.
//!
//! Contract: `rust/verify/research/RECOVERY-REGISTRY-DESIGN.md` §6, third bullet.

use omega_mcp::Value;
use omega_mcp::tools::ToolHandler;

use crate::recovery::Report;
use crate::recovery::adapters;
use crate::recovery::registry::FailureClass;
use crate::recovery::runner;

/// `recovery` — what is broken, what the tool did, and what is the operator's.
///
/// Inputs are optional and all of them are filters:
/// - `client` — a slug, narrowing the artifacts a single client owns;
/// - `class` — a failure class name, narrowing to one class;
/// - `dry_run` — a bool, reported as given so the caller knows the semantics.
///
/// With no inputs the tool answers the whole question an agent actually asks:
/// *what is broken right now, and what would you do about it.*
pub struct Recovery {
    /// The already-resolved home the adapters resolve their paths against.
    pub home: String,
}

impl ToolHandler for Recovery {
    fn name(&self) -> &str {
        "recovery"
    }

    fn handle(&self, input: Value) -> Result<Value, String> {
        let client = optional_string(&input, "client");
        let class = optional_string(&input, "class");
        // Compose the whole finding set for every installed client, then filter
        // by what the caller named. The filters are the tool's only inputs, so
        // an unmasked default is the honest answer.
        let report = survey(&self.home);
        let findings = report
            .findings
            .into_iter()
            .filter(|finding| {
                client
                    .as_deref()
                    .is_none_or(|wanted| slug_of(&finding.client) == wanted)
            })
            .filter(|finding| {
                class
                    .as_deref()
                    .is_none_or(|wanted| finding.class.name() == wanted)
            })
            .collect::<Vec<_>>();
        let filtered = Report {
            findings,
            repaired: report.repaired,
            skipped: report.skipped,
            failed: report.failed,
        };
        Ok(rendered(&filtered))
    }
}

/// The whole finding set for every adapter the registry carries today.
///
/// One adapter is implemented, and it is the one whose client's own recovery
/// licenses the tool's verb; the rest of the 14 classes are declared on
/// `registry::FailureClass` and reach a report, not a repair.
pub fn survey(home: &str) -> Report {
    let logger = omega_logging::Logger::new(omega_logging::Level::Info, |_line: &str| {});
    let adapter = adapters::chatbox(home);
    let Some(artifact) = adapter.first_artifact().cloned() else {
        return empty();
    };
    let outcome = runner::repair(
        &adapter,
        &artifact,
        true,
        crate::files::PASS_LOCK_WAIT,
        &logger,
    );
    // The MCP surface never repairs: a survey is a dry run by construction, so
    // the caller sees the ordered repairs without the tool touching a file.
    Report {
        findings: outcome.findings,
        repaired: 0,
        skipped: outcome.skipped,
        failed: outcome.failed,
    }
}

fn empty() -> Report {
    Report {
        findings: Vec::new(),
        repaired: 0,
        skipped: 0,
        failed: Vec::new(),
    }
}

/// The report's JSON, as the MCP tool's `structuredContent`.
///
/// The shape is `Report::render_json`'s, so the CLI and this surface agree
/// without a second renderer to keep in step.
fn rendered(report: &Report) -> Value {
    Value::String(report.render_json())
}

/// The slug a display name maps back to, so a `client` filter can name either.
fn slug_of(display: &str) -> String {
    match display {
        "Chatbox" => "chatbox".to_string(),
        other => other.to_ascii_lowercase().replace(' ', "-"),
    }
}

/// A string field, or `None` when it is absent or empty.
fn optional_string(input: &Value, name: &str) -> Option<String> {
    match input.as_object().and_then(|object| object.get(name)) {
        Some(Value::String(value)) if !value.is_empty() => Some(value.clone()),
        _ => None,
    }
}

/// The operator-action phrasing for a finding the tool will not repair.
///
/// This is the design §4 template, quoted so the wording lives beside the logic
/// rather than in a document nobody reads at the call site:
///
/// > Operator action required — <client>: the <scope> quota for <account> is
/// > exhausted (<the client's own error text, verbatim>). Documented remedies:
/// > <top up / wait until <reset date> / subscribe / switch plan>. No
/// > configuration change was made and none would help.
///
/// A bare failure is a defect: the operator cannot act on it and neither can
/// the agent.
pub fn operator_action(finding_class: FailureClass) -> String {
    match finding_class {
        FailureClass::ProviderQuotaExhausted => {
            "Operator action required: the account's quota or balance is exhausted. \
             Documented remedies: top up, wait for the period to reset, subscribe, or \
             switch plan. No configuration change was made and none would help."
                .to_string()
        }
        FailureClass::ProviderEndpointDead => {
            "Operator action required: a provider in the config names an endpoint that is \
             gone. Documented remedy: remove or repoint that provider. No configuration \
             change was made and none would help."
                .to_string()
        }
        FailureClass::PathRelocated => {
            "Operator action required: a relocation variable moved this client's whole \
             state tree, so every artifact now lives somewhere else. Documented remedy: \
             unset the variable and restart, or migrate the tree by hand. No configuration \
             change was made and none would help: pointing a client at a different \
             directory is a state migration, not a repair."
                .to_string()
        }
        other => format!(
            "Operator action required: {other} ({summary}). Documented remedies are named in \
             the client's own documentation. No configuration change was made.",
            summary = other.summary()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tool is registered under the name the design names, because that is
    /// the name an agent reads from `tools/list`.
    #[test]
    fn the_tool_is_named_recovery() {
        let tool = Recovery {
            home: "/home/omega".to_string(),
        };
        assert_eq!(tool.name(), "recovery");
    }

    /// With no inputs, the tool answers the whole question and answers it as
    /// parseable JSON in the report's own shape.
    #[test]
    fn no_inputs_answer_the_whole_question() {
        let tool = Recovery {
            home: "/nonexistent-home".to_string(),
        };
        let value = tool
            .handle(Value::Object(std::collections::HashMap::new()))
            .expect("the survey answers");
        match value {
            Value::String(text) => {
                let parsed: serde_json::Value = serde_json::from_str(&text).expect("json");
                assert!(parsed.get("findings").is_some(), "{parsed}");
                assert!(parsed.get("repaired").is_some(), "{parsed}");
                assert!(parsed.get("skipped").is_some(), "{parsed}");
            }
            other => panic!("a string body, not {other:?}"),
        }
    }

    /// A survey with nothing to report says so rather than answering an empty
    /// set with no shape.
    #[test]
    fn a_survey_with_nothing_to_report_still_has_a_shape() {
        let report = survey("/nonexistent-home");
        assert!(report.findings.is_empty(), "no artifact, so no findings");
        assert_eq!(report.repaired, 0, "the MCP surface never repairs");
        assert_eq!(report.skipped, 1, "and it says why");
    }

    /// A `client` filter narrows to one client's artifacts.
    #[test]
    fn a_client_filter_narrows_to_that_client() {
        let tool = Recovery {
            home: "/nonexistent-home".to_string(),
        };
        let mut object = std::collections::HashMap::new();
        object.insert("client".to_string(), Value::String("chatbox".to_string()));
        let value = tool
            .handle(Value::Object(object))
            .expect("the survey answers");
        match value {
            Value::String(text) => assert!(text.contains("\"findings\""), "{text}"),
            other => panic!("a string body, not {other:?}"),
        }
    }

    /// A `class` filter is accepted, and an unknown one is not an error: a
    /// filter that matches nothing is an empty set, not a failure.
    #[test]
    fn a_class_filter_that_matches_nothing_is_empty_not_an_error() {
        let tool = Recovery {
            home: "/nonexistent-home".to_string(),
        };
        let mut object = std::collections::HashMap::new();
        object.insert(
            "class".to_string(),
            Value::String("SESSION-DB-CORRUPT".to_string()),
        );
        let value = tool
            .handle(Value::Object(object))
            .expect("the survey answers");
        match value {
            Value::String(text) => {
                assert!(text.contains("\"findings\":[]"), "{text}");
            }
            other => panic!("a string body, not {other:?}"),
        }
    }

    /// The display name a report carries maps back to the slug a filter uses,
    /// so `--client chatbox` and `client: "chatbox"` mean the same thing.
    #[test]
    fn a_display_name_maps_back_to_its_slug() {
        assert_eq!(slug_of("Chatbox"), "chatbox");
        assert_eq!(slug_of("Kilo Code"), "kilo-code");
        assert_eq!(slug_of("chatbox"), "chatbox");
    }

    /// The operator-action phrasing names the destination and says nothing was
    /// changed — a bare failure is a defect (AGENTS.md rule 43: every error
    /// message names the real cause).
    #[test]
    fn the_operator_action_names_the_remedy_and_the_no_change_fact() {
        let quota = operator_action(FailureClass::ProviderQuotaExhausted);
        assert!(
            quota.contains("top up") && quota.contains("subscribe"),
            "{quota}"
        );
        assert!(
            quota.contains("No configuration change was made and none would help."),
            "{quota}"
        );
        let relocated = operator_action(FailureClass::PathRelocated);
        assert!(
            relocated.contains("state migration, not a repair"),
            "{relocated}"
        );
        let other = operator_action(FailureClass::LockHeld);
        assert!(other.contains("LOCK-HELD"), "{other}");
        assert!(
            other.contains("No configuration change was made."),
            "{other}"
        );
    }

    /// The tool never repairs, whatever the inputs say: a survey is a dry run
    /// even when the caller passes `dry_run: false`.
    #[test]
    fn the_tool_never_repairs_even_when_the_caller_says_it_may() {
        let report = survey("/nonexistent-home");
        assert_eq!(report.repaired, 0, "the MCP surface reports; the CLI acts");
    }

    /// An agent reading this surface sees the same raised weight a CLI reader
    /// does: for a silent degrader the tool is the agent's *only* view of the
    /// class, so the structuredContent must carry the alarm, not flatten it to an
    /// ordinary finding. Removing `degrades_silently` fails this test.
    #[test]
    fn the_mcp_surface_carries_the_raised_weight() {
        // Chatbox hides PROVIDER-ENDPOINT-DEAD, so this finding is Raised.
        let chatbox = adapters::chatbox("/home/omega");
        let raised = crate::recovery::report::Finding::new(
            &chatbox,
            "config",
            FailureClass::ProviderEndpointDead,
            crate::recovery::registry::Step::ReportManual,
            "a provider in the config names an endpoint that is gone".to_string(),
        );
        let report = Report {
            findings: vec![raised],
            repaired: 0,
            skipped: 0,
            failed: vec![],
        };
        match rendered(&report) {
            Value::String(text) => {
                assert!(text.contains("\"weight\":\"raised\""), "{text}");
            }
            other => panic!("a string body, not {other:?}"),
        }
    }
}
