//! Dynamic workflow gray-release config folding.
//!
//! Rust mirror of `packages/shared/src/dynamic-workflow-feature.ts` so the host channel
//! (`getDynamicWorkflowClientConfig`) and the renderer agree on the shape and the rules.
//! Two layers (docs/dynamic-workflow/launch.md):
//!   - offer (`offeredMode`): the env override (or, once wired, the server key) decides the default;
//!   - effective (`mode` / `enabled` / `userMode`): the user's explicit choice always wins.
//!
//! The server key (`/api/v1/client/configs` → `configs.dynamicWorkflow`) is a documented seam:
//! nc-code has no BigModel remote-config endpoint yet, so `resolve_offer` takes the remote value
//! as an `Option` and the channel passes `None` (fail-closed default `disabled`).

use serde_json::{json, Value};

/// Legal mode values, mirrored from `DYNAMIC_WORKFLOW_MODES`.
pub const DYNAMIC_WORKFLOW_MODES: [&str; 3] = ["disabled", "onDemand", "alwaysOn"];
/// Local override env var; the packaged main rewrites/deletes it before forking the host.
pub const ZCODE_DYNAMIC_WORKFLOW_MODE_ENV: &str = "ZCODE_DYNAMIC_WORKFLOW_MODE";
/// Fail-closed default when the server omits the key, the value is invalid, or the request fails.
pub const DEFAULT_DYNAMIC_WORKFLOW_MODE: &str = "disabled";

/// `None` for non-string / unknown / blank values (fail-closed, never guess).
pub fn normalize_mode(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    if DYNAMIC_WORKFLOW_MODES.contains(&value) {
        Some(value.to_string())
    } else {
        None
    }
}

/// `onDemand` and `alwaysOn` are both "on"; only `disabled` is off.
pub fn is_enabled(mode: &str) -> bool {
    mode != "disabled"
}

/// Build a fresh offer snapshot (no user choice applied yet).
fn offer_config(offered_mode: &str, source: &str) -> Value {
    json!({
        "mode": offered_mode,
        "enabled": is_enabled(offered_mode),
        "source": source,
        "offeredMode": offered_mode,
    })
}

/// Fold the local env override and the (future) server key into the offered mode.
/// Precedence: override > remote legal value > default. A present-but-invalid remote value
/// falls through to the default — the server withdrawing the key means off, never stale-on.
pub fn resolve_offer(env_mode: Option<&str>, remote: Option<&Value>) -> Value {
    if let Some(override_mode) = normalize_mode(env_mode) {
        return offer_config(&override_mode, "override");
    }
    let remote_mode = remote
        .and_then(|value| value.get("mode"))
        .and_then(|mode| mode.as_str())
        .and_then(|mode| normalize_mode(Some(mode)));
    match remote_mode {
        Some(mode) => offer_config(&mode, "remote"),
        None => offer_config(DEFAULT_DYNAMIC_WORKFLOW_MODE, "default"),
    }
}

/// Apply the user's explicit choice over an offer snapshot. Re-applying is idempotent: the offer
/// is rebuilt from `offeredMode`, so the host latches the offer and re-applies the latest choice
/// on every read (mirrors `applyDynamicWorkflowUserMode`).
pub fn apply_user_mode(offer: &Value, user_mode: Option<&str>) -> Value {
    let offered_mode = offer
        .get("offeredMode")
        .and_then(|mode| mode.as_str())
        .and_then(|mode| normalize_mode(Some(mode)))
        .unwrap_or_else(|| DEFAULT_DYNAMIC_WORKFLOW_MODE.to_string());
    let source = offer
        .get("source")
        .and_then(|value| value.as_str())
        .unwrap_or("default");
    let mut config = offer_config(&offered_mode, source);
    if let Some(choice) = normalize_mode(user_mode) {
        config["mode"] = json!(choice);
        config["enabled"] = json!(is_enabled(&choice));
        config["userMode"] = json!(choice);
    }
    config
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_known_modes_and_rejects_unknown() {
        assert_eq!(normalize_mode(Some("alwaysOn")), Some("alwaysOn".into()));
        assert_eq!(normalize_mode(Some(" onDemand ")), Some("onDemand".into()));
        assert_eq!(normalize_mode(Some("bogus")), None);
        assert_eq!(normalize_mode(Some("")), None);
        assert_eq!(normalize_mode(None), None);
    }

    #[test]
    fn env_override_wins_over_remote_and_default() {
        let remote = json!({ "mode": "alwaysOn" });
        let offer = resolve_offer(Some("onDemand"), Some(&remote));
        assert_eq!(offer["offeredMode"], json!("onDemand"));
        assert_eq!(offer["source"], json!("override"));
    }

    #[test]
    fn remote_legal_value_becomes_remote_offer() {
        let remote = json!({ "mode": "alwaysOn" });
        let offer = resolve_offer(None, Some(&remote));
        assert_eq!(offer["offeredMode"], json!("alwaysOn"));
        assert_eq!(offer["enabled"], json!(true));
        assert_eq!(offer["source"], json!("remote"));
    }

    #[test]
    fn missing_or_invalid_remote_falls_closed_to_disabled() {
        for remote in [json!({}), json!({ "mode": "bogus" }), Value::Null] {
            let offer = resolve_offer(None, Some(&remote));
            assert_eq!(offer["offeredMode"], json!("disabled"));
            assert_eq!(offer["enabled"], json!(false));
            assert_eq!(offer["source"], json!("default"));
        }
        let none = resolve_offer(None, None);
        assert_eq!(none["offeredMode"], json!("disabled"));
    }

    #[test]
    fn user_choice_overrides_even_disabled_offer() {
        let offer = resolve_offer(None, None);
        assert_eq!(offer["offeredMode"], json!("disabled"));
        let config = apply_user_mode(&offer, Some("alwaysOn"));
        assert_eq!(config["mode"], json!("alwaysOn"));
        assert_eq!(config["enabled"], json!(true));
        assert_eq!(config["userMode"], json!("alwaysOn"));
        // The offer is preserved so the settings row can still mark the default.
        assert_eq!(config["offeredMode"], json!("disabled"));
    }

    #[test]
    fn missing_or_invalid_user_mode_follows_offer() {
        let remote = json!({ "mode": "onDemand" });
        let offer = resolve_offer(None, Some(&remote));
        for user_mode in [None, Some(""), Some("bogus")] {
            let config = apply_user_mode(&offer, user_mode);
            assert_eq!(config["mode"], json!("onDemand"));
            assert_eq!(config["enabled"], json!(true));
            assert!(config.get("userMode").is_none() || config["userMode"].is_null());
        }
    }

    #[test]
    fn reapplying_user_mode_is_idempotent() {
        let offer = resolve_offer(Some("alwaysOn"), None);
        let once = apply_user_mode(&offer, Some("disabled"));
        let twice = apply_user_mode(&once, Some("disabled"));
        assert_eq!(once, twice);
        assert_eq!(twice["mode"], json!("disabled"));
        assert_eq!(twice["offeredMode"], json!("alwaysOn"));
    }

    #[test]
    fn is_enabled_matches_mode() {
        assert!(!is_enabled("disabled"));
        assert!(is_enabled("onDemand"));
        assert!(is_enabled("alwaysOn"));
    }
}
