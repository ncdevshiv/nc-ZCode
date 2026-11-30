//! Coding plan subscription channel — mirrors the disabled TS implementation
//! (`packages/services/src/coding-plan-subscription/codingPlanSubscriptionService.ts`).
//!
//! Purchase/subscription mutations fail with `CodingPlanPurchaseRemoved`; read methods
//! return explicit disabled/empty defaults. No network calls, no fake success.
//!
//! `getDynamicWorkflowClientConfig` is the one live producer: it folds the local env override
//! (and, once a remote-config endpoint lands, the server key) into the offered mode, then applies
//! the user's persisted `dynamicWorkflowMode` setting so the renderer receives the effective
//! config (`mode` / `enabled` / `offeredMode`). See `dynamic_workflow.rs`.

/// Handoff skeleton (pure data/types): serde persistence structs, port trait, Send/Sync markers.
pub mod handoff;
/// Dynamic workflow gray-release offer + user-choice folding (mirror of shared TS).
pub mod dynamic_workflow;

use std::sync::Arc;

use async_trait::async_trait;
use nc_code_channels::{CancelToken, Channel, ChannelContext, ChannelFailure};
use nc_code_rpc::WireValue;
use nc_code_service_core::ServiceArgs;
use serde_json::json;

use crate::dynamic_workflow::{apply_user_mode, resolve_offer, ZCODE_DYNAMIC_WORKFLOW_MODE_ENV};

const PURCHASE_REMOVED: &str = "CodingPlanPurchaseRemoved";

/// Coding plan subscription channel. `setting` is the host settings reader used to apply the
/// user's dynamic-workflow choice; `None` (tests / headless) means "follow the offer".
#[derive(Default)]
pub struct CodingPlanSubscriptionService {
    setting: Option<Arc<nc_code_services_config::setting::SettingService>>,
}

impl CodingPlanSubscriptionService {
    pub fn new() -> Arc<Self> {
        Arc::new(Self { setting: None })
    }

    /// Real host wiring: read the user's `dynamicWorkflowMode` from settings on each read.
    pub fn with_setting(setting: Arc<nc_code_services_config::setting::SettingService>) -> Arc<Self> {
        Arc::new(Self {
            setting: Some(setting),
        })
    }
}

fn removed() -> ChannelFailure {
    ChannelFailure::error(PURCHASE_REMOVED)
}

#[async_trait]
impl Channel for CodingPlanSubscriptionService {
    async fn call(
        &self,
        _ctx: &ChannelContext,
        command: &str,
        args: Vec<WireValue>,
        _cancel: CancelToken,
    ) -> Result<WireValue, ChannelFailure> {
        let _args = ServiceArgs::new(args);
        let response = match command {
            "batchPreview" => json!({ "items": [] }),
            "getStaticProducts" => json!({ "products": [], "teamProducts": [] }),
            "getStaticTeamProducts" => json!({ "teamProducts": [] }),
            "getStartPlanPreview" | "getForceUpdateConfig" => serde_json::Value::Null,
            "getOffPeakClientConfig" => json!({
                "enabled": false,
                "modelSelectionView": { "providers": [], "groups": [] }
            }),
            "getDynamicWorkflowClientConfig" => {
                let env_mode = std::env::var(ZCODE_DYNAMIC_WORKFLOW_MODE_ENV).ok();
                let offer = resolve_offer(env_mode.as_deref(), None);
                // Fault-tolerant: a settings read failure means "follow the offer", never a hard error.
                let user_mode = match &self.setting {
                    Some(setting) => setting.get().await.ok().and_then(|settings| {
                        settings
                            .get("dynamicWorkflowMode")
                            .and_then(|mode| mode.as_str())
                            .map(str::to_string)
                    }),
                    None => None,
                };
                apply_user_mode(&offer, user_mode.as_deref())
            }
            "getModelContextBudgetStrategy" => json!({ "strategy": "preflight-v1" }),
            "checkPendingOrders" => json!({ "orders": [] }),
            "queryStripeCards" | "getEnterprisePendingOrders" => json!([]),
            "checkPaypalSupport" => json!({ "supported": false }),
            "productInfo"
            | "preview"
            | "createSign"
            | "updateSign"
            | "checkPayment"
            | "bindStripeCard"
            | "unbindStripeCard"
            | "payStripe"
            | "createPaypalSetupToken"
            | "subscribePaypal"
            | "getEnterprisePricing"
            | "getEnterpriseBalance"
            | "calculateEnterpriseOrder"
            | "createEnterpriseOrder"
            | "cancelEnterpriseOrder"
            | "continueEnterpriseOrderPayment"
            | "checkEnterpriseOrderStatus" => return Err(removed()),
            other => return Err(ChannelFailure::method_not_found(other)),
        };
        Ok(WireValue::Json(response))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nc_code_channels::ClientMode;

    fn ctx() -> ChannelContext {
        ChannelContext::new("coding-plan-subscription", ClientMode::DesktopContinuous)
    }

    async fn call(command: &str) -> Result<WireValue, ChannelFailure> {
        CodingPlanSubscriptionService::new()
            .call(&ctx(), command, vec![], CancelToken::new())
            .await
    }

    fn json_value(value: WireValue) -> serde_json::Value {
        match value {
            WireValue::Json(value) => value,
            other => panic!("expected json wire value, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn disabled_reads_return_explicit_defaults() {
        let batch = json_value(call("batchPreview").await.expect("batch"));
        assert_eq!(batch["items"], json!([]));
        let offpeak = json_value(call("getOffPeakClientConfig").await.expect("offpeak"));
        assert_eq!(offpeak["enabled"], json!(false));
        assert_eq!(offpeak["modelSelectionView"]["providers"], json!([]));
        let dynamic = json_value(
            call("getDynamicWorkflowClientConfig")
                .await
                .expect("dynamic"),
        );
        // No setting reader wired in `new()`: the offer defaults fail-closed to disabled
        // and the effective mode equals the offered mode (no user choice applied).
        assert_eq!(dynamic["mode"], json!("disabled"));
        assert_eq!(dynamic["enabled"], json!(false));
        assert_eq!(dynamic["source"], json!("default"));
        assert_eq!(dynamic["offeredMode"], json!("disabled"));
        let strategy = json_value(
            call("getModelContextBudgetStrategy")
                .await
                .expect("strategy"),
        );
        assert_eq!(strategy["strategy"], json!("preflight-v1"));
    }

    #[tokio::test]
    async fn purchase_mutations_fail_closed_with_stable_code() {
        for method in [
            "productInfo",
            "preview",
            "payStripe",
            "createEnterpriseOrder",
            "checkEnterpriseOrderStatus",
        ] {
            let err = call(method).await.expect_err(method);
            let text = err.to_string();
            assert!(text.contains(PURCHASE_REMOVED), "{method}: {text}");
        }
    }

    #[tokio::test]
    async fn unknown_method_is_not_found() {
        let err = call("nope").await.expect_err("not found");
        let text = err.to_string().to_lowercase();
        assert!(text.contains("nope") || text.contains("method"));
    }
}
