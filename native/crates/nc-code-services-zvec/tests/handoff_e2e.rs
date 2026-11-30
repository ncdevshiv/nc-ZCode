//! Wire-contract round-trip for the zvec channel payloads (serde both ways).
//! Run: cargo nextest run -p nc-code-services-zvec

use nc_code_services_zvec::handoff::{
    CollectionSummary, DocumentInput, EmbeddingStatus, SearchHit, StatusPayload, UpsertInput,
};
use serde_json::json;

fn round_trip<T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug>(
    value: &T,
) {
    let raw = serde_json::to_string(value).expect("serialize");
    let back: T = serde_json::from_str(&raw).expect("deserialize");
    assert_eq!(&back, value);
}

#[test]
fn upsert_input_round_trips_with_metadata() {
    round_trip(&UpsertInput {
        collection: "notes".into(),
        documents: vec![DocumentInput {
            id: "doc1".into(),
            text: "hello world".into(),
            metadata: json!({ "kind": "note", "path": "a/b.md", "chunk": 2 }),
        }],
    });
}

#[test]
fn search_hit_and_collection_summary_round_trip() {
    round_trip(&SearchHit {
        id: "doc1".into(),
        score: 0.87,
        text: "hello".into(),
        metadata: json!({ "kind": "note" }),
    });
    round_trip(&CollectionSummary {
        name: "notes".into(),
        docs: 12,
        dimension: 768,
        metric: "Cosine".into(),
    });
}

#[test]
fn status_payload_round_trips_with_optional_fields_absent() {
    let raw = json!({
        "enabled": true,
        "runtime": "desktop",
        "embedding": { "model": "embeddinggemma-300m", "status": "ready" },
        "collections": []
    });
    let parsed: StatusPayload = serde_json::from_value(raw).expect("parse");
    assert_eq!(parsed.embedding.dimension, None);
    assert_eq!(parsed.embedding.reason, None);
    round_trip(&parsed);
}

#[test]
fn embedding_status_carries_failure_reason() {
    round_trip(&EmbeddingStatus {
        model: "embeddinggemma-300m".into(),
        status: "unavailable".into(),
        dimension: None,
        reason: Some("model download failed".into()),
    });
}
