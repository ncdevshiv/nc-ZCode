use nc_code_channels::{CancelToken, Channel, ChannelContext, ClientMode};
use nc_code_service_core::AppPaths;
use nc_code_services_coding_plan_subscription::CodingPlanSubscriptionService;
use serde_json::json;
use std::sync::Arc;

#[tokio::test]
async fn channel_contract_matches_disabled_ts_behavior() {
    let service = CodingPlanSubscriptionService::new();
    let ctx = ChannelContext::new("coding-plan-subscription", ClientMode::DesktopContinuous);

    let pending = service
        .call(&ctx, "checkPendingOrders", vec![], CancelToken::new())
        .await
        .expect("pending");
    let pending = match pending {
        nc_code_rpc::WireValue::Json(value) => value,
        other => panic!("expected json, got {other:?}"),
    };
    assert_eq!(pending["orders"], json!([]));

    let err = service
        .call(&ctx, "bindStripeCard", vec![], CancelToken::new())
        .await
        .expect_err("removed");
    assert!(err.to_string().contains("CodingPlanPurchaseRemoved"));
}

/// End-to-end host chain: the user's persisted `dynamicWorkflowMode` setting flows through the
/// real `SettingService` into the channel's effective config (`mode` / `enabled` / `offeredMode`).
#[tokio::test]
async fn dynamic_workflow_config_applies_persisted_user_choice() {
    let root = std::env::temp_dir().join(format!(
        "nc-coding-plan-dynamic-workflow-{}-{}",
        std::process::id(),
        uuid_now()
    ));
    std::fs::create_dir_all(&root).expect("temp root");
    let paths = AppPaths::new(root.join("home"), root.join("data"));
    let setting = Arc::new(nc_code_services_config::setting::SettingService::new(paths));

    let ctx = ChannelContext::new("coding-plan-subscription", ClientMode::DesktopContinuous);
    let call_dynamic = |service: Arc<CodingPlanSubscriptionService>| {
        let ctx = ctx.clone();
        async move {
            let value = service
                .call(
                    &ctx,
                    "getDynamicWorkflowClientConfig",
                    vec![],
                    CancelToken::new(),
                )
                .await
                .expect("dynamic config");
            match value {
                nc_code_rpc::WireValue::Json(value) => value,
                other => panic!("expected json, got {other:?}"),
            }
        }
    };

    // No user choice yet: with no server key and no env override, the offer is fail-closed disabled.
    let service = CodingPlanSubscriptionService::with_setting(Arc::clone(&setting));
    let config = call_dynamic(service).await;
    assert_eq!(config["offeredMode"], json!("disabled"));
    assert_eq!(config["mode"], json!("disabled"));
    assert_eq!(config["enabled"], json!(false));

    // The user chooses alwaysOn → persisted → the channel applies it over the same offer.
    setting
        .update(&json!({ "dynamicWorkflowMode": "alwaysOn" }), None)
        .await
        .expect("persist dynamicWorkflowMode");

    let service = CodingPlanSubscriptionService::with_setting(Arc::clone(&setting));
    let config = call_dynamic(service).await;
    assert_eq!(config["offeredMode"], json!("disabled"));
    assert_eq!(config["mode"], json!("alwaysOn"));
    assert_eq!(config["enabled"], json!(true));
    assert_eq!(config["userMode"], json!("alwaysOn"));

    let _ = std::fs::remove_dir_all(&root);
}

fn uuid_now() -> u128 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or_default()
}
