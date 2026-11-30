//! Wire payloads for the `zvec` channel (serde contract shared by service + tests).
//!
//! These structs are the positional-arg[0] bodies and the return shapes documented in
//! `specs/zvec-vector-store.md` §2. Keep them pure data — no zvec/FFI types here.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Auto-indexed collection for workspace text files.
pub const WORKSPACE_FILES_COLLECTION: &str = "workspace-files";
/// Auto-indexed collection for closed session turns.
pub const SESSION_HISTORY_COLLECTION: &str = "session-history";

fn default_top_k() -> u32 {
    10
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DocumentInput {
    pub id: String,
    pub text: String,
    /// Arbitrary metadata object. Known keys map to typed columns; the full object is
    /// also stored losslessly as `metaJson` and returned on fetch/search.
    #[serde(default)]
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UpsertInput {
    pub collection: String,
    pub documents: Vec<DocumentInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchInput {
    pub collection: String,
    pub query: String,
    #[serde(default = "default_top_k")]
    pub top_k: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CollectionRefInput {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IdsInput {
    pub collection: String,
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CreateCollectionInput {
    pub name: String,
    /// Overrides the embedder dimension when provided.
    #[serde(default)]
    pub dimension: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchHit {
    pub id: String,
    pub score: f32,
    pub text: String,
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CollectionSummary {
    pub name: String,
    pub docs: u64,
    pub dimension: u32,
    pub metric: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EmbeddingStatus {
    pub model: String,
    /// `ready` | `unavailable`
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimension: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StatusPayload {
    pub enabled: bool,
    /// `desktop` | `desktop_only`
    pub runtime: String,
    pub embedding: EmbeddingStatus,
    pub collections: Vec<CollectionSummary>,
}
