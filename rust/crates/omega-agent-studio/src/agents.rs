//! agents.rs — the permanent roster of named agents the tool dispatches to.
//!
//! An agent is a stable identity that pins one account and one model, so a
//! piece of work always runs on the same key (and spends the same quota)
//! instead of whichever account the rotation happens to pick — which is what
//! keeps a burst of quick tasks from consuming the accounts the heavy work
//! depends on.
//!
//! Ported from `omega/internal/autosvc/agents.go`. One documented difference in
//! mechanism, none in observable behaviour: Go's `agentCatalog` builds a bridge
//! server in-process and refreshes it to read the served catalog. This port
//! asks the running bridge for its model list instead, because the bridge's
//! construction lives in the daemon binary and duplicating it here would give
//! two places where a config field could be threaded differently. The answer is
//! the same list, and the fallback string is Go's exact one.

use std::io::Write;

use omega_logging::{Attr, Logger};
use omega_settings::settings::Settings;

const USAGE: &str = "\
usage: omega-auto-services agents [list] [--json]
       omega-auto-services agents run <name> -- <prompt words...>

list (the default) shows the registered roster with each agent's account,
model and whether that account can serve the model right now. run sends one
turn through the named agent and prints the reply.";

/// `omega-auto-services agents [list] [--json]` or `run <name> -- <prompt>`.
///
/// Go dispatches this from `runAgentsCommand`, which needs the daemon's
/// configuration; the same is true here, so a settings file that does not load
/// stops the roster rather than being listed without it.
pub fn run_agents_command(args: &[String], logger: &Logger) -> i32 {
    if !args.is_empty() && args[0] == "run" {
        if args.len() < 3 || args[2] != "--" {
            let _ = writeln!(std::io::stderr(), "{USAGE}");
            return 2;
        }
        let prompt = args[3..].join(" ");
        return run_agent_turn(&args[1], &prompt, logger);
    }
    if !args.is_empty() && args[0] != "list" && args[0] != "--json" {
        let _ = writeln!(std::io::stderr(), "{USAGE}");
        return 2;
    }
    let as_json = args.iter().any(|arg| arg == "--json");
    list_agents(as_json, logger)
}

/// One roster row, in the order a reader scans them.
struct Row {
    name: String,
    tier: String,
    purpose: String,
    account: String,
    model: String,
    state: String,
}

/// The roster, with each agent's live eligibility.
fn list_agents(as_json: bool, logger: &Logger) -> i32 {
    let settings = match load_settings() {
        Ok(settings) => settings,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "{error}");
            return 1;
        }
    };
    if settings.agents.persistent.is_empty() {
        println!(
            "no persistent agents registered; add agents.persistent entries to the settings file"
        );
        return 0;
    }
    let live = agent_catalog(logger);
    let mut rows: Vec<Row> = settings
        .agents
        .persistent
        .iter()
        .map(|agent| Row {
            name: agent.name.clone(),
            tier: {
                let tier = agent.tier.trim();
                if tier.is_empty() {
                    "primary".to_string()
                } else {
                    tier.to_string()
                }
            },
            purpose: agent.purpose.clone(),
            account: agent.account.clone(),
            model: agent.model.clone(),
            state: match &live {
                None => "no catalog (the bridge is not running)".to_string(),
                Some(ids) => agent_state(ids, &agent.account, &agent.model),
            },
        })
        .collect();
    rows.sort_by(|left, right| left.name.cmp(&right.name));

    if as_json {
        let encoded: Vec<String> = rows
            .iter()
            .map(|row| {
                format!(
                    "{{\"name\":{},\"tier\":{},\"purpose\":{},\"account\":{},\"model\":{},\"state\":{}}}",
                    json_string(&row.name),
                    json_string(&row.tier),
                    json_string(&row.purpose),
                    json_string(&row.account),
                    json_string(&row.model),
                    json_string(&row.state),
                )
            })
            .collect();
        println!("[\n  {}\n]", encoded.join(",\n  "));
        return 0;
    }
    println!(
        "{:<10} {:<8} {:<10} {:<48} {}",
        "NAME", "TIER", "ACCOUNT", "MODEL", "STATE"
    );
    for row in &rows {
        println!(
            "{:<10} {:<8} {:<10} {:<48} {}",
            row.name, row.tier, row.account, row.model, row.state
        );
    }
    0
}

/// The served ids the running bridge reports, or `None` when it is not
/// running. Asking the bridge keeps the roster honest about the same list
/// every client sees, and the caller reports Go's exact fallback string when
/// there is no answer.
fn agent_catalog(logger: &Logger) -> Option<Vec<ServedRow>> {
    let cfg = match crate::config::Config::load() {
        Ok(cfg) => cfg,
        Err(_) => return None,
    };
    let url = format!(
        "http://{}:{}/v1/models",
        if cfg.bridge_bind.is_empty() {
            "127.0.0.1"
        } else {
            &cfg.bridge_bind
        },
        cfg.bridge_port
    );
    let config = ureq::config::Config::builder()
        .http_status_as_error(false)
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let response = match agent.get(&url).call() {
        Ok(response) => response,
        Err(error) => {
            logger.warn(
                "agents could not reach the bridge",
                &[Attr::string("error", error.to_string())],
            );
            return None;
        }
    };
    let body = response.into_body().read_to_string().unwrap_or_default();
    Some(served_rows(&body))
}

/// The rows a `/v1/models` answer carries.
///
/// A catalog entry reports its qualified id and its bare model, and both are
/// needed: the id decides the family match and the model decides the model
/// match, so reading only the qualified id would compare a qualified string to
/// a bare one and never match. Read without a JSON derive because a malformed
/// answer must degrade to "the bridge is not running" rather than fail the
/// roster.
fn served_rows(body: &str) -> Vec<ServedRow> {
    let mut rows = Vec::new();
    let mut rest = body;
    while let Some(found) = rest.find("\"model\":") {
        let chunk = &rest[..found];
        let after_model = &rest[found + 8..];
        rest = after_model;
        if let Some(model) = value_after(after_model) {
            rows.push(ServedRow {
                id: string_field_near(chunk, "id").unwrap_or_default(),
                model,
            });
        }
    }
    rows
}

/// The string value of a JSON field, or None when the field is not present.
fn string_field_near(text: &str, field: &str) -> Option<String> {
    let marker = format!("\"{field}\":");
    let found = text.find(&marker)?;
    value_after(&text[found + marker.len()..])
}

/// The quoted string that begins at this position, with the leading and
/// trailing quotes removed. Reading forward from a marker that was already
/// consumed is what makes the scan work: searching for the field name again in
/// text that starts after it would find nothing.
fn value_after(rest: &str) -> Option<String> {
    let trimmed = rest.trim_start();
    let open = trimmed.find('"')?;
    let after = &trimmed[open + 1..];
    let close = after.find('"')?;
    Some(after[..close].to_string())
}

/// One served catalog row as the bridge reports it: the qualified id and the
/// bare model id the provider accepts.
struct ServedRow {
    id: String,
    model: String,
}

/// Whether the agent's account can serve its model now. The model is matched
/// by its bare id within the agent's family, because the served catalog
/// qualifies ids by family ("nvidia/<model>") while an agent names an account
/// ("nvidia1") that belongs to that family.
fn agent_state(catalog: &[ServedRow], account: &str, model: &str) -> String {
    let bare = bare_model_id(model, account);
    let family = agent_family(account);
    if family.is_empty() {
        // An agent without an account accepts whatever the rotation picks.
        return if catalog.iter().any(|row| row.model == bare) {
            "ready".to_string()
        } else {
            "model not in the served catalog".to_string()
        };
    }
    // Go compares the entry's bare model against the agent's bare model and
    // requires the entry's qualified id to start with the agent's family.
    for row in catalog {
        if row.model == bare && row.id.starts_with(&format!("{family}/")) {
            return "ready".to_string();
        }
    }
    "model not in the served catalog".to_string()
}

/// Strips the account prefix and then the family prefix from a model id,
/// leaving the id exactly as the served catalog carries it: NVIDIA's own ids
/// keep their org segment ("stepfun-ai/step-5-preview"), so only the qualifier
/// the tool adds is removed.
fn bare_model_id(model: &str, account: &str) -> String {
    let mut model = model;
    if !account.is_empty() {
        model = model.strip_prefix(&format!("{account}/")).unwrap_or(model);
        let family = agent_family(account);
        model = model.strip_prefix(&format!("{family}/")).unwrap_or(model);
    }
    model.to_string()
}

/// Strips the trailing digits from an account id, the same way the bridge
/// derives a family from it.
fn agent_family(account: &str) -> String {
    let trimmed = account.trim_end_matches(|c: char| c.is_ascii_digit());
    if trimmed.len() == account.len() {
        return String::new();
    }
    trimmed.to_ascii_lowercase()
}

/// Sends one turn through the named agent and prints the reply. The agent's
/// account and model are sent as-is so the bridge routes the turn to exactly
/// that key.
fn run_agent_turn(name: &str, prompt: &str, logger: &Logger) -> i32 {
    let settings = match load_settings() {
        Ok(settings) => settings,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "{error}");
            return 1;
        }
    };
    let Some(agent) = settings
        .agents
        .persistent
        .iter()
        .find(|agent| agent.name == name)
    else {
        let _ = writeln!(
            std::io::stderr(),
            "unknown agent {name:?}; run `omega-auto-services agents` for the roster"
        );
        return 2;
    };
    if prompt.trim().is_empty() {
        let _ = writeln!(std::io::stderr(), "a prompt is required");
        return 2;
    }
    let cfg = match crate::config::Config::load() {
        Ok(cfg) => cfg,
        Err(error) => {
            logger.error("configuration error", &[Attr::string("error", error)]);
            return 2;
        }
    };
    let token = cfg.bridge_token.trim();
    if token.is_empty() {
        let _ = writeln!(std::io::stderr(), "the bridge has no auth token configured");
        return 1;
    }
    let base = if cfg.bridge_bind.is_empty() {
        "127.0.0.1"
    } else {
        &cfg.bridge_bind
    };
    let port = if cfg.bridge_port == 0 {
        8091
    } else {
        cfg.bridge_port
    };
    let mut model = agent.model.clone();
    if !agent.account.is_empty() && !model.starts_with(&format!("{}/", agent.account)) {
        model = format!("{}/{model}", agent.account);
    }
    let url = format!("http://{base}:{port}/v1/chat/completions");
    let body = format!(
        "{{\"model\":{},\"max_tokens\":2048,\"messages\":[{{\"role\":\"user\",\"content\":{}}}]}}",
        json_string(&model),
        json_string(prompt)
    );
    let config = ureq::config::Config::builder()
        .http_status_as_error(false)
        .build();
    let agent_client = ureq::Agent::new_with_config(config);
    let response = match agent_client
        .post(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .send(body.as_bytes())
    {
        Ok(response) => response,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "the turn failed: {error}");
            return 1;
        }
    };
    let status = response.status().as_u16();
    let payload = response.into_body().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        let _ = writeln!(
            std::io::stderr(),
            "the turn was refused ({status}): {}",
            payload.trim()
        );
        return 1;
    }
    match first_message(&payload) {
        Some(content) => {
            println!("{content}");
            0
        }
        None => {
            let _ = writeln!(std::io::stderr(), "the provider answered without a message");
            1
        }
    }
}

/// The loaded settings, or the reason they could not be read.
fn load_settings() -> Result<Settings, String> {
    let settings_path = omega_settings::settings_path(&crate::env::default_lookup());
    omega_settings::load(&settings_path, &*crate::env::default_lookup())
        .map_err(|error| format!("reading {settings_path}: {error}"))
}

/// The first choice's message content, or `None` when the answer carries no
/// message part.
fn first_message(payload: &str) -> Option<String> {
    let marker = "\"content\"";
    let found = payload.find(marker)?;
    let rest = &payload[found + marker.len()..];
    let colon = rest.find(':')?;
    let rest = &rest[colon + 1..];
    let open = rest.find('"')?;
    let rest = &rest[open + 1..];
    let mut content = String::new();
    let mut escaped = false;
    for character in rest.chars() {
        if escaped {
            content.push(match character {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                other => other,
            });
            escaped = false;
            continue;
        }
        match character {
            '\\' => escaped = true,
            '"' => break,
            other => content.push(other),
        }
    }
    if content.is_empty() {
        None
    } else {
        Some(content)
    }
}

/// A JSON string literal, quoted and escaped.
fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// An agent without an account accepts whatever the rotation picks, so the
    /// bare id matching is what decides.
    #[test]
    fn the_bare_id_is_the_account_prefix_and_the_family_prefix_stripped() {
        assert_eq!(
            bare_model_id("nvidia1/stepfun-ai/step-5-preview", "nvidia1"),
            "stepfun-ai/step-5-preview"
        );
        assert_eq!(
            bare_model_id("nvidia/stepfun-ai/step-5-preview", "nvidia1"),
            "stepfun-ai/step-5-preview"
        );
        assert_eq!(
            bare_model_id("stepfun-ai/step-5-preview", ""),
            "stepfun-ai/step-5-preview"
        );
    }

    /// NVIDIA's own ids keep their org segment, so only the qualifier the tool
    /// adds is removed and an org segment survives.
    #[test]
    fn an_org_segment_survives_the_prefix_stripping() {
        assert_eq!(
            bare_model_id("nvidia2/moonshotai/kimi-k3.1-pro", "nvidia2"),
            "moonshotai/kimi-k3.1-pro"
        );
    }

    /// The family is the account with its trailing digits removed, lowercased.
    #[test]
    fn the_family_is_the_account_without_its_trailing_digits() {
        assert_eq!(agent_family("nvidia1"), "nvidia");
        assert_eq!(agent_family("hms12"), "hms");
        assert_eq!(agent_family("coarena"), "");
    }

    /// An account-qualified agent is ready when its family serves the model.
    #[test]
    fn an_account_qualified_agent_is_ready_when_its_family_serves_the_model() {
        let catalog = vec![
            ServedRow {
                id: "nvidia/stepfun-ai/step-5-preview".to_string(),
                model: "stepfun-ai/step-5-preview".to_string(),
            },
            ServedRow {
                id: "nvidia/moonshotai/kimi-k3.1-pro".to_string(),
                model: "moonshotai/kimi-k3.1-pro".to_string(),
            },
        ];
        assert_eq!(
            agent_state(&catalog, "nvidia1", "stepfun-ai/step-5-preview"),
            "ready"
        );
    }

    /// A model no catalog carries is not ready, and says so.
    #[test]
    fn a_model_not_in_the_catalog_is_not_ready() {
        let catalog = vec![ServedRow {
            id: "nvidia/stepfun-ai/step-5-preview".to_string(),
            model: "stepfun-ai/step-5-preview".to_string(),
        }];
        assert_eq!(
            agent_state(&catalog, "nvidia1", "moonshotai/kimi-k3.1-pro"),
            "model not in the served catalog"
        );
    }

    /// An agent with no account matches the bare id across every family.
    #[test]
    fn an_agent_without_an_account_matches_across_families() {
        let catalog = vec![ServedRow {
            id: "hms/some-model".to_string(),
            model: "some-model".to_string(),
        }];
        assert_eq!(agent_state(&catalog, "", "some-model"), "ready");
    }

    /// The ids a `/v1/models` answer carries are read without a JSON crate.
    #[test]
    fn the_served_rows_are_read_from_a_models_answer() {
        let body = r#"{"data":[{"id":"nvidia/stepfun-ai/step-5-preview","family":"nvidia","model":"stepfun-ai/step-5-preview"}]}"#;
        let rows = served_rows(body);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "nvidia/stepfun-ai/step-5-preview");
        assert_eq!(rows[0].model, "stepfun-ai/step-5-preview");
    }

    /// An answer carrying no ids reads as an empty catalog rather than a panic.
    #[test]
    fn an_answer_without_ids_reads_as_empty() {
        assert!(served_rows("{}").is_empty());
        assert!(served_rows("not json at all").is_empty());
    }

    /// The first choice's message content is returned, with its escapes read.
    #[test]
    fn the_first_message_content_is_read_with_its_escapes() {
        let payload = r#"{"choices":[{"message":{"role":"assistant","content":"line1\nline2"}}]}"#;
        assert_eq!(first_message(payload), Some("line1\nline2".to_string()));
    }

    /// An answer with no message part is None rather than an error.
    #[test]
    fn an_answer_without_a_message_is_none() {
        assert_eq!(first_message(r#"{"choices":[]}"#), None);
    }

    /// A JSON string is quoted and its escapes are written back.
    #[test]
    fn a_json_string_is_quoted_and_escaped() {
        assert_eq!(json_string("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(json_string("line\nbreak"), "\"line\\nbreak\"");
    }
}
