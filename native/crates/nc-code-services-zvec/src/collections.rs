//! zvec collection plumbing: schema, open/create, doc mapping, result mapping.
//!
//! All zvec FFI calls are synchronous and fast (local embedded DB); callers keep
//! them off await points by doing embedding (the async part) before locking the
//! collection.

use std::path::{Path, PathBuf};

use nc_code_service_core::ServiceError;
use zvec_rust::{
    Collection, CollectionSchema, DataType, Doc, FieldSchema, IndexParams, MetricType,
};

use crate::handoff::{CollectionSummary, DocumentInput, SearchHit};

pub const FIELD_ID: &str = "id";
pub const FIELD_TEXT: &str = "text";
pub const FIELD_KIND: &str = "kind";
pub const FIELD_PATH: &str = "path";
pub const FIELD_SESSION_ID: &str = "sessionId";
pub const FIELD_TURN_ID: &str = "turnId";
pub const FIELD_CREATED_AT: &str = "createdAt";
pub const FIELD_CONTENT_HASH: &str = "contentHash";
pub const FIELD_CHUNK: &str = "chunk";
pub const FIELD_META_JSON: &str = "metaJson";
pub const FIELD_EMBEDDING: &str = "embedding";

/// Cosine/HNSW defaults (m=16, ef_construction=200) — same values as the zvec README.
pub const HNSW_M: i32 = 16;
pub const HNSW_EF_CONSTRUCTION: i32 = 200;

pub fn validate_collection_name(name: &str) -> Result<(), ServiceError> {
    let valid = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if valid {
        Ok(())
    } else {
        Err(ServiceError::invalid_params(format!(
            "invalid collection name: {name:?} (use [a-z0-9][a-z0-9-_]{{0,63}})"
        )))
    }
}

pub fn collection_dir(root: &Path, name: &str) -> PathBuf {
    root.join(name)
}

/// Maps zvec errors onto the channel failure shape with an explicit name.
pub fn zvec_error(error: zvec_rust::Error) -> ServiceError {
    ServiceError::named("ZvecError", error.message)
}

/// Builds the collection schema: scalar columns for metadata + FTS on `text` +
/// HNSW/Cosine vector field. `dimension` comes from the embedder (or explicit
/// createCollection override).
pub fn build_schema(name: &str, dimension: u32) -> Result<CollectionSchema, ServiceError> {
    let mut text_field =
        FieldSchema::new(FIELD_TEXT, DataType::String, false, 0).map_err(zvec_error)?;
    let fts_params = IndexParams::fts(None, None, None).map_err(zvec_error)?;
    text_field
        .set_index_params(&fts_params)
        .map_err(zvec_error)?;

    let schema = CollectionSchema::builder(name)
        .add_field(FieldSchema::new(FIELD_ID, DataType::String, false, 0).map_err(zvec_error)?)
        .add_field(text_field)
        .add_field(FieldSchema::new(FIELD_KIND, DataType::String, true, 0).map_err(zvec_error)?)
        .add_field(FieldSchema::new(FIELD_PATH, DataType::String, true, 0).map_err(zvec_error)?)
        .add_field(
            FieldSchema::new(FIELD_SESSION_ID, DataType::String, true, 0).map_err(zvec_error)?,
        )
        .add_field(FieldSchema::new(FIELD_TURN_ID, DataType::String, true, 0).map_err(zvec_error)?)
        .add_field(
            FieldSchema::new(FIELD_CREATED_AT, DataType::Int64, true, 0).map_err(zvec_error)?,
        )
        .add_field(
            FieldSchema::new(FIELD_CONTENT_HASH, DataType::String, true, 0).map_err(zvec_error)?,
        )
        .add_field(FieldSchema::new(FIELD_CHUNK, DataType::Int32, true, 0).map_err(zvec_error)?)
        .add_field(
            FieldSchema::new(FIELD_META_JSON, DataType::String, true, 0).map_err(zvec_error)?,
        )
        .add_vector_field(
            FIELD_EMBEDDING,
            DataType::VectorFp32,
            dimension,
            IndexParams::hnsw(MetricType::Cosine, HNSW_M, HNSW_EF_CONSTRUCTION)
                .map_err(zvec_error)?,
        )
        .build()
        .map_err(zvec_error)?;
    Ok(schema)
}

/// Opens an existing collection, creating it (with the schema) when missing.
pub fn open_or_create(root: &Path, name: &str, dimension: u32) -> Result<Collection, ServiceError> {
    validate_collection_name(name)?;
    let dir = collection_dir(root, name);
    let exists =
        dir.is_dir() && std::fs::read_dir(&dir).is_ok_and(|mut entries| entries.next().is_some());
    if exists {
        return Collection::open(&dir.to_string_lossy(), None).map_err(zvec_error);
    }
    // zvec's create requires a non-existing path; drop an empty leftover dir first.
    if dir.is_dir() {
        let _ = std::fs::remove_dir(&dir);
    }
    std::fs::create_dir_all(root).map_err(|error| {
        ServiceError::named("ZvecError", format!("create zvec root failed: {error}"))
    })?;
    let schema = build_schema(name, dimension)?;
    let collection =
        Collection::create_and_open(&dir.to_string_lossy(), &schema, None).map_err(zvec_error)?;
    write_collection_meta(&dir, dimension);
    Ok(collection)
}

const META_FILE: &str = "zcode-meta.json";

/// Persists `{dimension, metric}` next to the collection: the zvec public API does
/// not expose schema field introspection after reopen, and the Settings UI needs
/// dimension/metric without the embedder being involved.
pub fn write_collection_meta(dir: &Path, dimension: u32) {
    let meta = serde_json::json!({ "dimension": dimension, "metric": "Cosine" });
    let _ = std::fs::write(dir.join(META_FILE), meta.to_string());
}

fn read_collection_meta(dir: &Path) -> (u32, String) {
    let fallback = (0u32, "Cosine".to_string());
    let Ok(raw) = std::fs::read(dir.join(META_FILE)) else {
        return fallback;
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&raw) else {
        return fallback;
    };
    (
        value
            .get("dimension")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
            .unwrap_or(0),
        value
            .get("metric")
            .and_then(|v| v.as_str())
            .unwrap_or("Cosine")
            .to_string(),
    )
}

fn metadata_string(metadata: &serde_json::Value, key: &str) -> Option<String> {
    metadata
        .get(key)
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

fn metadata_i64(metadata: &serde_json::Value, key: &str) -> Option<i64> {
    metadata.get(key).and_then(|value| value.as_i64())
}

/// Builds a zvec doc: pk + scalar columns + lossless metadata JSON + vector.
pub fn build_doc(document: &DocumentInput, vector: &[f32]) -> Result<Doc, ServiceError> {
    let mut doc = Doc::new().map_err(zvec_error)?;
    doc.set_pk(&document.id);
    doc.add_string(FIELD_ID, &document.id).map_err(zvec_error)?;
    doc.add_string(FIELD_TEXT, &document.text)
        .map_err(zvec_error)?;
    let metadata = &document.metadata;
    if let Some(kind) = metadata_string(metadata, FIELD_KIND) {
        doc.add_string(FIELD_KIND, &kind).map_err(zvec_error)?;
    }
    if let Some(path) = metadata_string(metadata, FIELD_PATH) {
        doc.add_string(FIELD_PATH, &path).map_err(zvec_error)?;
    }
    if let Some(session_id) = metadata_string(metadata, FIELD_SESSION_ID) {
        doc.add_string(FIELD_SESSION_ID, &session_id)
            .map_err(zvec_error)?;
    }
    if let Some(turn_id) = metadata_string(metadata, FIELD_TURN_ID) {
        doc.add_string(FIELD_TURN_ID, &turn_id)
            .map_err(zvec_error)?;
    }
    if let Some(created_at) = metadata_i64(metadata, FIELD_CREATED_AT) {
        doc.add_i64(FIELD_CREATED_AT, created_at)
            .map_err(zvec_error)?;
    }
    if let Some(content_hash) = metadata_string(metadata, FIELD_CONTENT_HASH) {
        doc.add_string(FIELD_CONTENT_HASH, &content_hash)
            .map_err(zvec_error)?;
    }
    if let Some(chunk) = metadata.get(FIELD_CHUNK).and_then(|value| value.as_i64()) {
        doc.add_i32(FIELD_CHUNK, chunk as i32).map_err(zvec_error)?;
    }
    doc.add_string(FIELD_META_JSON, &metadata.to_string())
        .map_err(zvec_error)?;
    doc.add_vector_f32(FIELD_EMBEDDING, vector)
        .map_err(zvec_error)?;
    Ok(doc)
}

/// Reads an optional string column; absent fields (restricted queries, schema
/// evolution) are `None`, not an error.
fn get_string_lossy(doc: &Doc, name: &str) -> Option<String> {
    doc.get_string(name).ok().flatten()
}

/// Maps a result/fetch doc back to a wire hit; metadata comes from `metaJson`.
pub fn doc_to_hit(doc: &Doc, include_score: bool) -> Result<SearchHit, ServiceError> {
    let id = get_string_lossy(doc, FIELD_ID)
        .or_else(|| doc.get_pk().map(str::to_string))
        .unwrap_or_default();
    let text = get_string_lossy(doc, FIELD_TEXT).unwrap_or_default();
    let metadata = get_string_lossy(doc, FIELD_META_JSON)
        .and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok())
        .unwrap_or(serde_json::Value::Null);
    Ok(SearchHit {
        id,
        score: if include_score { doc.get_score() } else { 0.0 },
        text,
        metadata,
    })
}

/// Summarizes a collection from its stats + the persisted `zcode-meta.json`.
pub fn collection_summary(
    root: &Path,
    name: &str,
    collection: &Collection,
) -> Result<CollectionSummary, ServiceError> {
    let stats = collection.stats().map_err(zvec_error)?;
    let (dimension, metric) = read_collection_meta(&collection_dir(root, name));
    Ok(CollectionSummary {
        name: name.to_string(),
        docs: stats.doc_count,
        dimension,
        metric,
    })
}
