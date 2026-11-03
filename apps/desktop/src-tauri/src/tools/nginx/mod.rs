use serde_json::{json, Value};

mod generate;
mod lint;
mod model;

const ACTIONS: &[&str] = &["generate", "lint"];

#[cfg(test)]
pub(crate) fn supported_actions() -> &'static [&'static str] {
    ACTIONS
}

pub fn execute(action: &str, payload: &Value) -> Result<Value, String> {
    if !ACTIONS.contains(&action) {
        return Err(format!("unsupported nginx action: {action}"));
    }
    match action {
        "generate" => generate::generate(payload),
        "lint" => lint_action(payload),
        _ => Err(format!("unsupported nginx action: {action}")),
    }
}

fn lint_action(payload: &Value) -> Result<Value, String> {
    let config = payload["config"].as_str().unwrap_or_default();
    if config.trim().is_empty() {
        return Err("config is empty".into());
    }
    let issues = lint::collect(config);
    let valid = !issues.iter().any(|issue| issue.level == "error");
    Ok(json!({
        "valid": valid,
        "issues": issues,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_actions_include_generate_and_lint() {
        assert!(supported_actions().contains(&"generate"));
        assert!(supported_actions().contains(&"lint"));
    }

    #[test]
    fn unknown_action_fails_explicitly() {
        let error = execute("render", &json!({})).expect_err("must fail");
        assert!(error.contains("unsupported nginx action"));
    }

    #[test]
    fn empty_lint_config_fails_explicitly() {
        let error = execute("lint", &json!({ "config": "  " })).expect_err("must fail");
        assert!(error.contains("config is empty"));
    }
}
