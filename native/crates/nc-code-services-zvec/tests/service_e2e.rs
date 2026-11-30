//! Service-level e2e: real zvec engine (bundled C library) + deterministic embedder.
//! Run: cargo nextest run -p nc-code-services-zvec

use std::sync::Arc;

use nc_code_channels::{CancelToken, Channel, ChannelContext, ClientMode};
use nc_code_rpc::WireValue;
use nc_code_service_core::AppPaths;
use nc_code_services_zvec::{DeterministicEmbedder, ZvecService};
use serde_json::{json, Value};

fn ctx() -> ChannelContext {
    ChannelContext::new("zvec-e2e", ClientMode::DesktopContinuous)
}

fn service_in(root: &tempfile::TempDir) -> Arc<ZvecService> {
    let paths = AppPaths::new(root.path().join("home"), root.path().join("data"));
    ZvecService::with_runtime(
        &paths,
        Arc::new(DeterministicEmbedder::new(64)),
        Some(true),
        None,
    )
}

async fn call(service: &ZvecService, command: &str, params: Value) -> Value {
    let value = service
        .call(
            &ctx(),
            command,
            vec![WireValue::Json(params)],
            CancelToken::new(),
        )
        .await
        .unwrap_or_else(|error| panic!("{command} failed: {:?}", error.payload()));
    match value {
        WireValue::Json(value) => value,
        other => panic!("{command} returned non-JSON: {other:?}"),
    }
}

#[tokio::test]
async fn create_upsert_search_fts_fetch_delete_drop_round_trip() {
    let root = tempfile::TempDir::new().unwrap();
    let service = service_in(&root);

    let created = call(
        &service,
        "createCollection",
        json!({ "name": "notes", "dimension": 64 }),
    )
    .await;
    assert_eq!(created["name"], "notes");
    assert_eq!(created["dimension"], 64);
    assert_eq!(created["metric"], "Cosine");

    call(
        &service,
        "upsert",
        json!({
            "collection": "notes",
            "documents": [
                { "id": "doc-rust", "text": "The Rust host stores terminal sessions in the blocking pool.", "metadata": { "kind": "note" } },
                { "id": "doc-zvec", "text": "zvec is a vector database with HNSW and full-text search.", "metadata": { "kind": "note" } },
                { "id": "doc-cat", "text": "My cat sleeps on the keyboard every afternoon.", "metadata": { "kind": "diary" } }
            ]
        }),
    )
    .await;

    let search = call(
        &service,
        "search",
        json!({ "collection": "notes", "query": "vector database full-text search", "topK": 2 }),
    )
    .await;
    assert_eq!(
        search[0]["id"], "doc-zvec",
        "closest doc by lexical vector: {search}"
    );

    let fts = call(
        &service,
        "fts",
        json!({ "collection": "notes", "query": "keyboard", "topK": 3 }),
    )
    .await;
    assert_eq!(fts[0]["id"], "doc-cat", "fts should hit the cat doc: {fts}");

    let hybrid = call(
        &service,
        "hybrid",
        json!({ "collection": "notes", "query": "keyboard", "topK": 3 }),
    )
    .await;
    assert!(hybrid
        .as_array()
        .unwrap()
        .iter()
        .any(|hit| hit["id"] == "doc-cat"));

    let fetched = call(
        &service,
        "fetch",
        json!({ "collection": "notes", "ids": ["doc-rust"] }),
    )
    .await;
    assert_eq!(fetched[0]["id"], "doc-rust");
    assert!(fetched[0]["text"]
        .as_str()
        .unwrap()
        .contains("blocking pool"));
    assert_eq!(fetched[0]["metadata"]["kind"], "note");

    let deleted = call(
        &service,
        "deleteDocs",
        json!({ "collection": "notes", "ids": ["doc-cat"] }),
    )
    .await;
    assert_eq!(deleted["deleted"], 1);

    let stats = call(&service, "stats", json!({ "name": "notes" })).await;
    assert_eq!(stats["docs"], 2);

    let listed = call(&service, "listCollections", json!({})).await;
    assert_eq!(listed[0]["name"], "notes");

    call(&service, "dropCollection", json!({ "name": "notes" })).await;
    let listed_after_drop = call(&service, "listCollections", json!({})).await;
    assert!(listed_after_drop.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn search_persists_across_service_restart() {
    let root = tempfile::TempDir::new().unwrap();
    {
        let service = service_in(&root);
        call(&service, "createCollection", json!({ "name": "persist" })).await;
        call(
            &service,
            "upsert",
            json!({
                "collection": "persist",
                "documents": [{ "id": "p1", "text": "embedding gemma runs locally on CPU" }]
            }),
        )
        .await;
    }
    // New service instance over the same data dir (host restart semantics).
    let reopened = service_in(&root);
    let search = call(
        &reopened,
        "search",
        json!({ "collection": "persist", "query": "gemma local cpu", "topK": 1 }),
    )
    .await;
    assert_eq!(search[0]["id"], "p1");
}

#[tokio::test]
async fn rejects_bad_collection_names_and_unknown_collections() {
    let root = tempfile::TempDir::new().unwrap();
    let service = service_in(&root);

    let bad = service
        .call(
            &ctx(),
            "createCollection",
            vec![WireValue::Json(json!({ "name": "Bad Name!" }))],
            CancelToken::new(),
        )
        .await;
    assert!(bad.is_err(), "invalid name must fail");

    let missing = service
        .call(
            &ctx(),
            "search",
            vec![WireValue::Json(
                json!({ "collection": "nope", "query": "x" }),
            )],
            CancelToken::new(),
        )
        .await;
    assert!(missing.is_err(), "search on unknown collection must fail");
}

#[tokio::test]
async fn non_desktop_runtime_reports_desktop_only_and_refuses_writes() {
    let root = tempfile::TempDir::new().unwrap();
    let paths = AppPaths::new(root.path().join("home"), root.path().join("data"));
    let service = ZvecService::with_runtime(
        &paths,
        Arc::new(DeterministicEmbedder::new(64)),
        Some(false),
        None,
    );

    let status = call(&service, "getStatus", json!({})).await;
    assert_eq!(status["runtime"], "desktop_only");
    assert_eq!(status["embedding"]["status"], "ready");

    let result = service
        .call(
            &ctx(),
            "upsert",
            vec![WireValue::Json(json!({
                "collection": "notes",
                "documents": [{ "id": "a", "text": "hello" }]
            }))],
            CancelToken::new(),
        )
        .await;
    assert!(result.is_err(), "non-desktop runtimes must refuse writes");
}

#[tokio::test]
async fn disabled_flag_refuses_operations_but_status_still_reports() {
    let root = tempfile::TempDir::new().unwrap();
    let paths = AppPaths::new(root.path().join("home"), root.path().join("data"));
    let service = ZvecService::with_runtime(
        &paths,
        Arc::new(DeterministicEmbedder::new(64)),
        Some(true),
        Some(Arc::new(|| nc_code_services_zvec::ZvecRuntimeConfig {
            enabled: false,
            auto_index_workspace_files: false,
            auto_index_sessions: false,
        })),
    );

    let status = call(&service, "getStatus", json!({})).await;
    assert_eq!(status["enabled"], false);

    let result = service
        .call(
            &ctx(),
            "createCollection",
            vec![WireValue::Json(json!({ "name": "notes" }))],
            CancelToken::new(),
        )
        .await;
    assert!(result.is_err(), "disabled zvec must refuse writes");
}
