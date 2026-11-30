//! `Zvec` tool — the model's access to the local vector store (knowledge
//! upsert / vector + FTS + hybrid search). Thin adapter over the `zvec` channel
//! service; fails closed when the service is not injected (non-desktop runtime).

use async_trait::async_trait;
use nc_code_services_zvec::handoff::{
    CollectionRefInput, CreateCollectionInput, DocumentInput, IdsInput, SearchInput, UpsertInput,
};
use serde_json::{json, Value};

use crate::tools::{AsyncTool, ToolContext, ToolContract, ToolError, ToolErrorCode};

const MAX_TOP_K: u32 = 100;
const MAX_DOCUMENTS: usize = 200;
const MAX_TEXT_CHARS: usize = 64 * 1024;

pub struct ZvecTool;

impl ZvecTool {
    pub fn new() -> Self {
        Self
    }

    fn service<'a>(
        &self,
        ctx: &'a ToolContext,
    ) -> Result<&'a nc_code_services_zvec::ZvecService, ToolError> {
        ctx.zvec.as_deref().ok_or_else(|| {
            ToolError::new(
                ToolErrorCode::ExecutionFailed,
                "zvec service is not available in this runtime",
            )
        })
    }

    fn require_collection(&self, input: &Value) -> Result<String, ToolError> {
        input
            .get("collection")
            .and_then(|value| value.as_str())
            .map(str::to_string)
            .ok_or_else(|| ToolError::new(ToolErrorCode::InvalidInput, "collection is required"))
    }

    fn require_query(&self, input: &Value) -> Result<String, ToolError> {
        input
            .get("query")
            .and_then(|value| value.as_str())
            .map(str::to_string)
            .ok_or_else(|| ToolError::new(ToolErrorCode::InvalidInput, "query is required"))
    }

    fn top_k(&self, input: &Value) -> u32 {
        input
            .get("topK")
            .and_then(|value| value.as_u64())
            .map(|value| value.min(MAX_TOP_K as u64) as u32)
            .unwrap_or(10)
    }

    fn documents(&self, input: &Value) -> Result<Vec<DocumentInput>, ToolError> {
        let raw = input
            .get("documents")
            .and_then(|value| value.as_array())
            .ok_or_else(|| {
                ToolError::new(ToolErrorCode::InvalidInput, "documents array is required")
            })?;
        if raw.len() > MAX_DOCUMENTS {
            return Err(ToolError::new(
                ToolErrorCode::InvalidInput,
                format!("documents limited to {MAX_DOCUMENTS} per call"),
            ));
        }
        raw.iter()
            .map(|entry| {
                let id = entry
                    .get("id")
                    .and_then(|value| value.as_str())
                    .ok_or_else(|| {
                        ToolError::new(ToolErrorCode::InvalidInput, "document.id is required")
                    })?;
                let text = entry
                    .get("text")
                    .and_then(|value| value.as_str())
                    .ok_or_else(|| {
                        ToolError::new(ToolErrorCode::InvalidInput, "document.text is required")
                    })?;
                if text.chars().count() > MAX_TEXT_CHARS {
                    return Err(ToolError::new(
                        ToolErrorCode::InvalidInput,
                        format!("document.text exceeds {MAX_TEXT_CHARS} chars"),
                    ));
                }
                Ok(DocumentInput {
                    id: id.to_string(),
                    text: text.to_string(),
                    metadata: entry.get("metadata").cloned().unwrap_or(Value::Null),
                })
            })
            .collect()
    }

    fn ids(&self, input: &Value) -> Result<Vec<String>, ToolError> {
        let raw = input
            .get("ids")
            .and_then(|value| value.as_array())
            .ok_or_else(|| ToolError::new(ToolErrorCode::InvalidInput, "ids array is required"))?;
        Ok(raw
            .iter()
            .filter_map(|value| value.as_str().map(str::to_string))
            .collect())
    }

    fn failure(error: nc_code_service_core::ServiceError) -> ToolError {
        ToolError::new(ToolErrorCode::ExecutionFailed, error.message)
    }
}

impl Default for ZvecTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl AsyncTool for ZvecTool {
    fn contract(&self) -> ToolContract {
        ToolContract {
            name: "Zvec".to_string(),
            description: "Local vector store (semantic knowledge base). Store text with \
             `upsert`, then retrieve with `search` (semantic), `fts` (keyword) or `hybrid` \
             (both, merged). Manage named collections with listCollections / createCollection \
             / dropCollection / stats. Text is embedded locally; no data leaves the machine."
                .to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["search", "fts", "hybrid", "upsert", "fetch", "delete",
                                 "listCollections", "createCollection", "dropCollection",
                                 "describeCollection", "stats"],
                        "description": "Operation to run against the local vector store"
                    },
                    "collection": {"type": "string", "description": "Collection name ([a-z0-9-_])"},
                    "query": {"type": "string", "description": "Search query (search/fts/hybrid)"},
                    "documents": {
                        "type": "array",
                        "description": "Documents for upsert: [{id, text, metadata?}]",
                        "items": {"type": "object"}
                    },
                    "ids": {"type": "array", "items": {"type": "string"}, "description": "Document ids for fetch/delete"},
                    "topK": {"type": "integer", "description": "Max results (1-100, default 10)"},
                    "dimension": {"type": "integer", "description": "createCollection vector dimension override"}
                },
                "required": ["action"],
            }),
            read_only: true,
            destructive: false,
            concurrent_safe: true,
            side_effect_scope: super::SCOPE_WORKSPACE,
            timeout_ms: 60_000,
            max_output_bytes: 20_000,
            max_model_bytes: 10_000,
            preview_direction: "head",
        }
    }

    fn is_read_only_invocation(&self, input: &Value) -> bool {
        !matches!(
            input.get("action").and_then(|action| action.as_str()),
            Some("upsert" | "delete" | "createCollection" | "dropCollection")
        )
    }

    async fn execute(&self, input: &Value, ctx: &ToolContext) -> Result<String, ToolError> {
        let service = self.service(ctx)?;
        let action = input
            .get("action")
            .and_then(|value| value.as_str())
            .ok_or_else(|| ToolError::new(ToolErrorCode::InvalidInput, "action is required"))?;
        let result = match action {
            "search" => {
                service
                    .search(SearchInput {
                        collection: self.require_collection(input)?,
                        query: self.require_query(input)?,
                        top_k: self.top_k(input),
                    })
                    .await
            }
            "fts" => {
                service
                    .fts(SearchInput {
                        collection: self.require_collection(input)?,
                        query: self.require_query(input)?,
                        top_k: self.top_k(input),
                    })
                    .await
            }
            "hybrid" => {
                service
                    .hybrid(SearchInput {
                        collection: self.require_collection(input)?,
                        query: self.require_query(input)?,
                        top_k: self.top_k(input),
                    })
                    .await
            }
            "upsert" => {
                service
                    .upsert(UpsertInput {
                        collection: self.require_collection(input)?,
                        documents: self.documents(input)?,
                    })
                    .await
            }
            "fetch" => {
                service
                    .fetch(IdsInput {
                        collection: self.require_collection(input)?,
                        ids: self.ids(input)?,
                    })
                    .await
            }
            "delete" => {
                service
                    .delete_docs(IdsInput {
                        collection: self.require_collection(input)?,
                        ids: self.ids(input)?,
                    })
                    .await
            }
            "listCollections" => service.list_collections().await,
            "createCollection" => {
                service
                    .create_collection(CreateCollectionInput {
                        name: self.require_collection(input)?,
                        dimension: input
                            .get("dimension")
                            .and_then(|value| value.as_u64())
                            .map(|value| value as u32),
                    })
                    .await
            }
            "dropCollection" => {
                service
                    .drop_collection(CollectionRefInput {
                        name: self.require_collection(input)?,
                    })
                    .await
            }
            "describeCollection" => {
                service
                    .describe_collection(CollectionRefInput {
                        name: self.require_collection(input)?,
                    })
                    .await
            }
            "stats" => {
                service
                    .stats(CollectionRefInput {
                        name: self.require_collection(input)?,
                    })
                    .await
            }
            other => {
                return Err(ToolError::new(
                    ToolErrorCode::InvalidInput,
                    format!("unknown zvec action: {other}"),
                ))
            }
        };
        let value = result.map_err(Self::failure)?;
        Ok(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};

    fn ctx(zvec: Option<Arc<nc_code_services_zvec::ZvecService>>) -> ToolContext {
        ToolContext {
            workspace_root: PathBuf::from("."),
            full_access: true,
            interactive: false,
            trace_id: "t".to_string(),
            turn_id: "turn".to_string(),
            read_state: Arc::new(Mutex::new(HashSet::new())),
            cancel: Arc::new(AtomicBool::new(false)),
            todos: crate::tools::todo::new_todo_store(),
            provider_config: None,
            session_id: "test-session".to_string(),
            model_ref: None,
            tool_call_id: None,
            plan_mode: false,
            ask_user: None,
            plan: None,
            subagent: None,
            background: None,
            sessions: None,
            workflow: None,
            automation: None,
            browser: None,
            computer: None,
            zvec,
            offpeak: None,
            kernel: None,
        }
    }

    fn service_in(root: &Path) -> Arc<nc_code_services_zvec::ZvecService> {
        let paths = nc_code_service_core::AppPaths::new(root.join("home"), root.join("data"));
        nc_code_services_zvec::ZvecService::with_runtime(
            &paths,
            Arc::new(nc_code_services_zvec::DeterministicEmbedder::new(64)),
            Some(true),
            None,
        )
    }

    #[test]
    fn contract_is_read_only_and_mutating_actions_require_authorization() {
        let tool = ZvecTool::new();
        let contract = tool.contract();
        assert_eq!(contract.name, "Zvec");
        assert!(contract.read_only);
        assert!(tool.is_read_only_invocation(&json!({ "action": "search" })));
        assert!(tool.is_read_only_invocation(&json!({ "action": "stats" })));
        assert!(!tool.is_read_only_invocation(&json!({ "action": "upsert" })));
        assert!(!tool.is_read_only_invocation(&json!({ "action": "delete" })));
    }

    #[tokio::test]
    async fn execute_fails_closed_without_the_service() {
        let tool = ZvecTool::new();
        let error = tool
            .execute(
                &json!({ "action": "search", "collection": "notes", "query": "x" }),
                &ctx(None),
            )
            .await
            .expect_err("must fail closed");
        assert!(error.message.contains("not available"));
    }

    #[tokio::test]
    async fn execute_upsert_then_search_round_trip_through_the_service() {
        let root = tempfile::TempDir::new().unwrap();
        let service = service_in(root.path());
        let tool = ZvecTool::new();
        let context = ctx(Some(service));

        tool.execute(
            &json!({ "action": "createCollection", "collection": "notes" }),
            &context,
        )
        .await
        .expect("createCollection");
        tool.execute(
            &json!({
                "action": "upsert",
                "collection": "notes",
                "documents": [
                    { "id": "d1", "text": "zvec is a local vector database with HNSW search", "metadata": { "kind": "note" } },
                    { "id": "d2", "text": "The cat sleeps on the keyboard." }
                ]
            }),
            &context,
        )
        .await
        .expect("upsert");

        let search = tool
            .execute(
                &json!({ "action": "search", "collection": "notes", "query": "vector database hnsw", "topK": 1 }),
                &context,
            )
            .await
            .expect("search");
        let hits: Value = serde_json::from_str(&search).unwrap();
        assert_eq!(hits[0]["id"], "d1");

        let fts = tool
            .execute(
                &json!({ "action": "fts", "collection": "notes", "query": "keyboard", "topK": 1 }),
                &context,
            )
            .await
            .expect("fts");
        let hits: Value = serde_json::from_str(&fts).unwrap();
        assert_eq!(hits[0]["id"], "d2");

        // Mutating call is denied by the standard fail-closed authorization gate
        // (no full access, no interactive client).
        let denied = tool
            .execute(
                &json!({ "action": "delete", "collection": "notes", "ids": ["d2"] }),
                &ToolContext {
                    full_access: false,
                    interactive: false,
                    ..ctx(None)
                },
            )
            .await;
        assert!(denied.is_err(), "unauthorized mutation must be denied");
    }
}
