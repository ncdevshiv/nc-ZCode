//! Runtime client config channel (`coding-plan-subscription`).
//!
//! Only the generic, non-purchase config methods survive the Z.ai claim boundary:
//! dynamic workflow rollout, off-peak rollout, context-budget strategy and force-update.
//! Coding-plan purchase/team/enterprise methods are removed product surface and fail
//! explicitly instead of pretending to work.
//!
//! Rollout flags are **local decisions** here: the TS service reads
//! `{origin}/api/v1/client/configs`, and this build keeps no zcode cloud connection other
//! than auth/token claim and account/model setup (`specs/disabled-features.md`). Off-peak is
//! `enabled:false` (its scheduler is a zcode cloud service) and force-update is `null`.
//!
//! Dynamic workflow is the one live producer: it folds the operator env override (and, once
//! a remote-config endpoint lands, the server key) into the offered mode via the shared
//! `nc_code_services_coding_plan_subscription::dynamic_workflow` fold, then applies the
//! user's persisted `dynamicWorkflowMode` setting. The same fold drives the renderer's shared
//! helper, so host and renderer agree on the effective `{mode, enabled, source, offeredMode}`.

use std::sync::Arc;

use async_trait::async_trait;
use nc_code_channels::{CancelToken, Channel, ChannelContext, ChannelFailure};
use nc_code_rpc::WireValue;
use nc_code_service_core::ServiceArgs;
use nc_code_services_coding_plan_subscription::dynamic_workflow;
use nc_code_services_config::setting::SettingService;
use serde_json::{json, Value};

use crate::selection::ModelSelectionService;

pub struct RuntimeConfigService {
    selection: Arc<ModelSelectionService>,
    /// Optional `SettingService` so `getDynamicWorkflowClientConfig` applies the user's
    /// persisted `dynamicWorkflowMode` choice. `None` (headless / some tests) means "follow
    /// the offer", never a hard error.
    setting: Option<Arc<SettingService>>,
}

impl RuntimeConfigService {
    pub fn new(selection: Arc<ModelSelectionService>) -> Arc<Self> {
        Arc::new(Self {
            selection,
            setting: None,
        })
    }

    /// Attach the `SettingService` after construction (the provider is built before config's
    /// setting is handed to it in the composition root). The `Arc` is not yet shared then.
    pub fn set_setting(&mut self, setting: Arc<SettingService>) {
        self.setting = Some(setting);
    }

    /// Fold the env override (operator) into the offered mode, then apply the user's persisted
    /// `dynamicWorkflowMode`. A settings read failure means "follow the offer", never an error.
    async fn dynamic_workflow(&self) -> Value {
        let env_mode = std::env::var(dynamic_workflow::ZCODE_DYNAMIC_WORKFLOW_MODE_ENV).ok();
        let offer = dynamic_workflow::resolve_offer(env_mode.as_deref(), None);
        let user_mode = match &self.setting {
            Some(setting) => setting.get().await.ok().and_then(|settings| {
                settings
                    .get("dynamicWorkflowMode")
                    .and_then(|mode| mode.as_str())
                    .map(str::to_string)
            }),
            None => None,
        };
        dynamic_workflow::apply_user_mode(&offer, user_mode.as_deref())
    }

    async fn off_peak(&self) -> Value {
        let view = self
            .selection
            .view(None)
            .await
            .unwrap_or_else(|_| json!({"revision": 0, "providers": []}));
        // The model selection view is local provider state; the rollout flag is not
        // fetched, so off-peak task scheduling stays unavailable in this build.
        json!({
            "enabled": false,
            "modelSelectionView": view,
        })
    }
}

#[async_trait]
impl Channel for RuntimeConfigService {
    async fn call(
        &self,
        _ctx: &ChannelContext,
        command: &str,
        args: Vec<WireValue>,
        _cancel: CancelToken,
    ) -> Result<WireValue, ChannelFailure> {
        let args = ServiceArgs::new(args);
        match command {
            // forceRefresh is part of the TS signature; there is no remote snapshot to refresh.
            "getDynamicWorkflowClientConfig" => {
                let _ = args
                    .json(0)?
                    .and_then(|options| options.get("forceRefresh").and_then(Value::as_bool));
                Ok(WireValue::Json(self.dynamic_workflow().await))
            }
            "getOffPeakClientConfig" => {
                let _ = args
                    .json(0)?
                    .and_then(|options| options.get("forceRefresh").and_then(Value::as_bool));
                Ok(WireValue::Json(self.off_peak().await))
            }
            "getModelContextBudgetStrategy" => Ok(WireValue::Json(json!("preflight-v1"))),
            "getForceUpdateConfig" => Ok(WireValue::Json(Value::Null)),
            other if is_removed_purchase_method(other) => Err(ChannelFailure::error_named(
                "CodingPlanPurchaseRemoved",
                format!("coding-plan purchase flow is not part of this product: {other}"),
            )),
            other => Err(ChannelFailure::method_not_found(other)),
        }
    }
}

fn is_removed_purchase_method(command: &str) -> bool {
    matches!(
        command,
        "batchPreview"
            | "getStaticProducts"
            | "getStaticTeamProducts"
            | "getStartPlanPreview"
            | "productInfo"
            | "preview"
            | "createSign"
            | "updateSign"
            | "checkPayment"
            | "checkPendingOrders"
            | "queryStripeCards"
            | "bindStripeCard"
            | "unbindStripeCard"
            | "payStripe"
            | "checkPaypalSupport"
            | "createPaypalSetupToken"
            | "subscribePaypal"
            | "getEnterprisePricing"
            | "getEnterpriseBalance"
            | "calculateEnterpriseOrder"
            | "createEnterpriseOrder"
            | "getEnterprisePendingOrders"
            | "cancelEnterpriseOrder"
            | "continueEnterpriseOrderPayment"
            | "checkEnterpriseOrderStatus"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use nc_code_channels::ClientMode;

    fn services(tag: &str) -> crate::ProviderServices {
        let root = std::env::temp_dir().join(format!(
            "zcode-runtime-config-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        crate::ProviderServices::new(nc_code_service_core::AppPaths::new(
            root.join("home"),
            root.join("data"),
        ))
    }

    fn ctx() -> ChannelContext {
        ChannelContext::new("runtime-config", ClientMode::DesktopContinuous)
    }

    #[tokio::test]
    async fn removed_purchase_methods_are_named_errors() {
        let services = services("removed");
        let error = Channel::call(
            services.runtime_config.as_ref(),
            &ctx(),
            "createSign",
            vec![],
            CancelToken::new(),
        )
        .await
        .expect_err("purchase method removed");
        assert!(
            error.to_string().contains("CodingPlanPurchaseRemoved"),
            "{error}"
        );
    }

    #[tokio::test]
    async fn workflow_offpeak_and_force_update_are_local() {
        let services = services("local");
        let workflow = Channel::call(
            services.runtime_config.as_ref(),
            &ctx(),
            "getDynamicWorkflowClientConfig",
            vec![],
            CancelToken::new(),
        )
        .await
        .expect("workflow config");
        let WireValue::Json(workflow) = workflow else {
            panic!("workflow config must be JSON");
        };
        // No env override and no persisted user choice → the offer's fail-closed default
        // (`disabled` per launch.md, not the old hand-rolled `onDemand`).
        assert_eq!(workflow["mode"], json!("disabled"));
        assert_eq!(workflow["source"], json!("default"));
        assert_eq!(workflow["enabled"], json!(false));

        let off_peak = Channel::call(
            services.runtime_config.as_ref(),
            &ctx(),
            "getOffPeakClientConfig",
            vec![],
            CancelToken::new(),
        )
        .await
        .expect("off-peak config");
        let WireValue::Json(off_peak) = off_peak else {
            panic!("off-peak config must be JSON");
        };
        assert_eq!(off_peak["enabled"], json!(false));
        // Off-peak still carries the real local model-selection view.
        assert!(off_peak["modelSelectionView"].is_object(), "{off_peak}");

        let force_update = Channel::call(
            services.runtime_config.as_ref(),
            &ctx(),
            "getForceUpdateConfig",
            vec![],
            CancelToken::new(),
        )
        .await
        .expect("force update config");
        let WireValue::Json(force_update) = force_update else {
            panic!("force update config must be JSON");
        };
        assert_eq!(force_update, Value::Null);
    }
}
