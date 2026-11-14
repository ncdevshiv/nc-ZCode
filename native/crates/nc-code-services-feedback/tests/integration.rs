//! Feedback is local-only after the cloud surface was removed, but `create` is a real
//! persisted ticket: an empty/unsupported id made the renderer report success for a
//! ticket that did not exist.

use serde_json::json;

#[tokio::test]
async fn create_persists_a_ticket_and_list_reads_it_back() {
    use nc_code_channels::{CancelToken, Channel, ChannelContext, ClientMode};
    use nc_code_rpc::WireValue;

    let root = std::env::temp_dir().join(format!("zcode-feedback-it-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("root");
    let service = nc_code_services_feedback::FeedbackService::new_with_local_store(root.clone());
    let ctx = ChannelContext::new("feedback-it", ClientMode::DesktopContinuous);

    let created = service
        .call(
            &ctx,
            "create",
            vec![WireValue::Json(json!({
                "title": "Crash on launch",
                "description": "details",
                "type": "bug"
            }))],
            CancelToken::new(),
        )
        .await
        .expect("create");
    let WireValue::Json(created) = created else {
        panic!("create JSON");
    };
    let id = created["id"].as_str().expect("id");
    assert!(!id.is_empty(), "create must return a real ticket id");
    assert_eq!(created["title"], "Crash on launch");

    let listed = service
        .call(
            &ctx,
            "list",
            vec![WireValue::Json(json!({}))],
            CancelToken::new(),
        )
        .await
        .expect("list");
    let WireValue::Json(listed) = listed else {
        panic!("list JSON");
    };
    assert_eq!(listed["total"], 1, "{listed}");
    assert_eq!(listed["items"][0]["id"], id);
    let _ = std::fs::remove_dir_all(&root);
}
