//! `zvec` channel service: local vector store over zvec-rust with pluggable
//! (self-hosted) text embeddings. See `specs/zvec-vector-store.md`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use nc_code_channels::{
    CancelToken, Channel, ChannelContext, ChannelFailure, EventBus, EventSubscription,
};
use nc_code_rpc::WireValue;
use nc_code_service_core::{AppPaths, ServiceArgs, ServiceError};
use serde_json::{json, Value};
use zvec_rust::{Collection, Fts, MultiQuery, SearchQuery, SubQuery};

use crate::collections::{
    self, collection_dir, collection_summary, doc_to_hit, open_or_create, validate_collection_name,
    FIELD_EMBEDDING, FIELD_TEXT,
};
use crate::embedding::{EmbedderStatus, SharedEmbedder};
use crate::handoff::{
    CollectionRefInput, CreateCollectionInput, IdsInput, SearchHit, SearchInput, StatusPayload,
    UpsertInput,
};

/// Runtime flags injected from the app settings document (`zvecEnabled`, …).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZvecRuntimeConfig {
    pub enabled: bool,
    pub auto_index_workspace_files: bool,
    pub auto_index_sessions: bool,
}

impl Default for ZvecRuntimeConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_index_workspace_files: true,
            auto_index_sessions: true,
        }
    }
}

/// Pull-style settings source; the composition root wires this to `SettingService`
/// so the service always sees the current document without a dependency cycle.
pub type ConfigSource = Arc<dyn Fn() -> ZvecRuntimeConfig + Send + Sync>;

pub struct ZvecService {
    root: PathBuf,
    embedder: SharedEmbedder,
    collections: Mutex<HashMap<String, Arc<Collection>>>,
    events: EventBus,
    is_desktop_runtime: Option<bool>,
    config_source: Option<ConfigSource>,
}

impl ZvecService {
    pub fn new(paths: &AppPaths, embedder: SharedEmbedder) -> Arc<Self> {
        Self::build(paths, embedder, None, None)
    }

    /// `is_desktop_runtime`: `None` decides from `ZCODE_PROCESS_LABEL` (same rule as
    /// the skills service); `config_source` overrides the default-all-on flags.
    pub fn with_runtime(
        paths: &AppPaths,
        embedder: SharedEmbedder,
        is_desktop_runtime: Option<bool>,
        config_source: Option<ConfigSource>,
    ) -> Arc<Self> {
        Self::build(paths, embedder, is_desktop_runtime, config_source)
    }

    fn build(
        paths: &AppPaths,
        embedder: SharedEmbedder,
        is_desktop_runtime: Option<bool>,
        config_source: Option<ConfigSource>,
    ) -> Arc<Self> {
        ensure_zvec_initialized();
        Arc::new(Self {
            root: paths.nc_code_data_root().join("zvec"),
            embedder,
            collections: Mutex::new(HashMap::new()),
            events: EventBus::default(),
            is_desktop_runtime,
            config_source,
        })
    }

    pub fn embedder(&self) -> &SharedEmbedder {
        &self.embedder
    }

    pub fn root_dir(&self) -> &PathBuf {
        &self.root
    }

    pub fn config(&self) -> ZvecRuntimeConfig {
        self.config_source
            .as_ref()
            .map(|source| source())
            .unwrap_or_default()
    }

    /// Same capability rule as `nc-code-services-extensions/src/skills.rs`.
    pub fn is_desktop_runtime(&self) -> bool {
        self.is_desktop_runtime.unwrap_or_else(|| {
            std::env::var("ZCODE_PROCESS_LABEL")
                .map(|value| !value.trim().is_empty())
                .unwrap_or(true)
        })
    }

    fn ensure_enabled(&self) -> Result<(), ServiceError> {
        if self.config().enabled {
            Ok(())
        } else {
            Err(ServiceError::named(
                "ZvecDisabled",
                "zvec is disabled in settings",
            ))
        }
    }

    fn ensure_desktop(&self) -> Result<(), ServiceError> {
        if self.is_desktop_runtime() {
            Ok(())
        } else {
            Err(ServiceError::named(
                "DesktopOnly",
                "the local vector store runs only in the desktop runtime",
            ))
        }
    }

    /// Ensures the embedder can actually produce vectors right now.
    fn ensure_embedder_ready(&self) -> Result<(), ServiceError> {
        match self.embedder.status() {
            EmbedderStatus::Ready => Ok(()),
            EmbedderStatus::Unavailable { reason } => Err(ServiceError::named(
                "EmbedderUnavailable",
                format!("embedding model unavailable: {reason}"),
            )),
        }
    }

    fn cached_collection(&self, name: &str) -> Option<Arc<Collection>> {
        self.collections
            .lock()
            .expect("zvec collections lock")
            .get(name)
            .cloned()
    }

    fn store_collection(&self, name: &str, collection: Arc<Collection>) {
        self.collections
            .lock()
            .expect("zvec collections lock")
            .insert(name.to_string(), collection);
    }

    /// Returns the collection, creating it (with schema) when missing.
    fn collection(
        &self,
        name: &str,
        dimension_override: Option<u32>,
    ) -> Result<Arc<Collection>, ServiceError> {
        validate_collection_name(name)?;
        if let Some(cached) = self.cached_collection(name) {
            return Ok(cached);
        }
        let dimension = dimension_override.unwrap_or_else(|| self.embedder.dimension());
        let collection = Arc::new(open_or_create(&self.root, name, dimension)?);
        self.store_collection(name, collection.clone());
        Ok(collection)
    }

    /// Returns an existing collection; never creates one (read paths).
    fn existing_collection(&self, name: &str) -> Result<Arc<Collection>, ServiceError> {
        validate_collection_name(name)?;
        if let Some(cached) = self.cached_collection(name) {
            return Ok(cached);
        }
        let dir = collection_dir(&self.root, name);
        if !dir.is_dir() {
            return Err(ServiceError::invalid_params(format!(
                "collection not found: {name}"
            )));
        }
        let collection = Arc::new(
            Collection::open(&dir.to_string_lossy(), None).map_err(collections::zvec_error)?,
        );
        self.store_collection(name, collection.clone());
        Ok(collection)
    }

    fn publish(&self, reason: &str) {
        self.events
            .send(WireValue::Json(json!({ "reason": reason })));
    }

    pub async fn get_status(&self) -> Result<Value, ServiceError> {
        let config = self.config();
        let runtime = if self.is_desktop_runtime() {
            "desktop"
        } else {
            "desktop_only"
        };
        let (embedder_status, embedder_reason) = match self.embedder.status() {
            EmbedderStatus::Ready => ("ready", None),
            EmbedderStatus::Unavailable { reason } => ("unavailable", Some(reason)),
        };
        let mut collections = Vec::new();
        if self.is_desktop_runtime() {
            if let Ok(names) = std::fs::read_dir(&self.root) {
                let mut names: Vec<String> = names
                    .flatten()
                    .filter(|entry| entry.path().is_dir())
                    .map(|entry| entry.file_name().to_string_lossy().to_string())
                    .collect();
                names.sort();
                for name in names {
                    if let Ok(collection) = self.existing_collection(&name) {
                        collections.push(collection_summary(&self.root, &name, &collection)?);
                    }
                }
            }
        }
        Ok(serde_json::to_value(StatusPayload {
            enabled: config.enabled,
            runtime: runtime.to_string(),
            embedding: crate::handoff::EmbeddingStatus {
                model: self.embedder.model_id().to_string(),
                status: embedder_status.to_string(),
                dimension: Some(self.embedder.dimension()),
                reason: embedder_reason,
            },
            collections,
        })
        .unwrap_or(Value::Null))
    }

    pub async fn create_collection(
        &self,
        input: CreateCollectionInput,
    ) -> Result<Value, ServiceError> {
        self.ensure_enabled()?;
        self.ensure_desktop()?;
        self.ensure_embedder_ready()?;
        let collection = self.collection(&input.name, input.dimension)?;
        let summary = collection_summary(&self.root, &input.name, &collection)?;
        self.publish("zvec-collection-created");
        Ok(serde_json::to_value(summary).unwrap_or(Value::Null))
    }

    pub async fn list_collections(&self) -> Result<Value, ServiceError> {
        self.ensure_enabled()?;
        let mut names: Vec<String> = std::fs::read_dir(&self.root)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| entry.path().is_dir())
                    .map(|entry| entry.file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        let mut out = Vec::new();
        for name in names {
            let collection = self.existing_collection(&name)?;
            out.push(
                serde_json::to_value(collection_summary(&self.root, &name, &collection)?)
                    .unwrap_or(Value::Null),
            );
        }
        Ok(Value::Array(out))
    }

    pub async fn describe_collection(
        &self,
        input: CollectionRefInput,
    ) -> Result<Value, ServiceError> {
        self.ensure_enabled()?;
        let collection = self.existing_collection(&input.name)?;
        let summary = collection_summary(&self.root, &input.name, &collection)?;
        Ok(serde_json::to_value(summary).unwrap_or(Value::Null))
    }

    pub async fn drop_collection(&self, input: CollectionRefInput) -> Result<Value, ServiceError> {
        self.ensure_enabled()?;
        self.ensure_desktop()?;
        validate_collection_name(&input.name)?;
        let removed = self
            .collections
            .lock()
            .expect("zvec collections lock")
            .remove(&input.name);
        if let Some(collection) = removed {
            if let Ok(owned) = Arc::try_unwrap(collection) {
                let _ = owned.close();
            }
        }
        let dir = collection_dir(&self.root, &input.name);
        if dir.is_dir() {
            std::fs::remove_dir_all(&dir).map_err(|error| {
                ServiceError::named("ZvecError", format!("drop collection failed: {error}"))
            })?;
        }
        self.publish("zvec-collection-dropped");
        Ok(json!({ "dropped": true }))
    }

    pub async fn upsert(&self, input: UpsertInput) -> Result<Value, ServiceError> {
        self.ensure_enabled()?;
        self.ensure_desktop()?;
        self.ensure_embedder_ready()?;
        if input.documents.is_empty() {
            return Err(ServiceError::invalid_params("documents must not be empty"));
        }
        let vectors = self
            .embedder
            .embed(input.documents.iter().map(|doc| doc.text.clone()).collect())
            .await?;
        let collection = self.collection(&input.collection, None)?;
        let documents = input.documents.clone();
        let write = tokio::task::spawn_blocking(move || -> Result<u64, ServiceError> {
            let mut docs = Vec::with_capacity(documents.len());
            for (document, vector) in documents.iter().zip(vectors.iter()) {
                docs.push(collections::build_doc(document, vector)?);
            }
            let refs: Vec<&zvec_rust::Doc> = docs.iter().collect();
            let result = collection.upsert(&refs).map_err(collections::zvec_error)?;
            Ok(result.success_count)
        })
        .await
        .map_err(|error| {
            ServiceError::named("ZvecError", format!("upsert task failed: {error}"))
        })??;
        self.publish("zvec-docs-upserted");
        Ok(json!({ "upserted": write }))
    }

    pub async fn search(&self, input: SearchInput) -> Result<Value, ServiceError> {
        self.ensure_enabled()?;
        self.ensure_embedder_ready()?;
        let top_k = clamp_top_k(input.top_k);
        let vector = self.embedder.embed_query(input.query.clone()).await?;
        let collection = self.existing_collection(&input.collection)?;
        let hits = tokio::task::spawn_blocking(move || -> Result<Vec<SearchHit>, ServiceError> {
            let query = SearchQuery::new(FIELD_EMBEDDING, &vector, top_k as i32)
                .map_err(collections::zvec_error)?;
            let found = collection.query(&query).map_err(collections::zvec_error)?;
            found
                .iter()
                .map(|doc| doc_to_hit(doc, true))
                .collect::<Result<Vec<_>, _>>()
        })
        .await
        .map_err(|error| {
            ServiceError::named("ZvecError", format!("search task failed: {error}"))
        })??;
        Ok(serde_json::to_value(hits).unwrap_or(Value::Null))
    }

    pub async fn fts(&self, input: SearchInput) -> Result<Value, ServiceError> {
        self.ensure_enabled()?;
        let top_k = clamp_top_k(input.top_k);
        let query_text = input.query.clone();
        let collection = self.existing_collection(&input.collection)?;
        let hits = tokio::task::spawn_blocking(move || -> Result<Vec<SearchHit>, ServiceError> {
            let mut fts = Fts::new().map_err(collections::zvec_error)?;
            fts.set_match_string(&query_text)
                .map_err(collections::zvec_error)?;
            let query = SearchQuery::fts(FIELD_TEXT, &fts, top_k as i32)
                .map_err(collections::zvec_error)?;
            let found = collection.query(&query).map_err(collections::zvec_error)?;
            found
                .iter()
                .map(|doc| doc_to_hit(doc, true))
                .collect::<Result<Vec<_>, _>>()
        })
        .await
        .map_err(|error| ServiceError::named("ZvecError", format!("fts task failed: {error}")))??;
        Ok(serde_json::to_value(hits).unwrap_or(Value::Null))
    }

    pub async fn hybrid(&self, input: SearchInput) -> Result<Value, ServiceError> {
        self.ensure_enabled()?;
        self.ensure_embedder_ready()?;
        let top_k = clamp_top_k(input.top_k);
        let vector = self.embedder.embed_query(input.query.clone()).await?;
        let query_text = input.query.clone();
        let collection = self.existing_collection(&input.collection)?;
        let hits = tokio::task::spawn_blocking(move || -> Result<Vec<SearchHit>, ServiceError> {
            let mut vector_sub = SubQuery::new().map_err(collections::zvec_error)?;
            vector_sub
                .set_field_name(FIELD_EMBEDDING)
                .map_err(collections::zvec_error)?;
            vector_sub
                .set_query_vector(&vector)
                .map_err(collections::zvec_error)?;
            let mut fts = Fts::new().map_err(collections::zvec_error)?;
            fts.set_match_string(&query_text)
                .map_err(collections::zvec_error)?;
            let mut fts_sub = SubQuery::new().map_err(collections::zvec_error)?;
            fts_sub
                .set_field_name(FIELD_TEXT)
                .map_err(collections::zvec_error)?;
            fts_sub.set_fts(&fts).map_err(collections::zvec_error)?;
            let mut multi = MultiQuery::new().map_err(collections::zvec_error)?;
            multi
                .add_sub_query(&vector_sub)
                .map_err(collections::zvec_error)?;
            multi
                .add_sub_query(&fts_sub)
                .map_err(collections::zvec_error)?;
            let _ = multi.set_topk(top_k as i32);
            let _ = multi.set_rerank_rrf(60);
            let found = collection
                .multi_query(&multi)
                .map_err(collections::zvec_error)?;
            found
                .iter()
                .map(|doc| doc_to_hit(doc, true))
                .collect::<Result<Vec<_>, _>>()
        })
        .await
        .map_err(|error| {
            ServiceError::named("ZvecError", format!("hybrid task failed: {error}"))
        })??;
        Ok(serde_json::to_value(hits).unwrap_or(Value::Null))
    }

    pub async fn fetch(&self, input: IdsInput) -> Result<Value, ServiceError> {
        self.ensure_enabled()?;
        if input.ids.is_empty() {
            return Err(ServiceError::invalid_params("ids must not be empty"));
        }
        let collection = self.existing_collection(&input.collection)?;
        let ids = input.ids.clone();
        let hits = tokio::task::spawn_blocking(move || -> Result<Vec<SearchHit>, ServiceError> {
            let pks: Vec<&str> = ids.iter().map(String::as_str).collect();
            let found = collection.fetch(&pks).map_err(collections::zvec_error)?;
            found
                .iter()
                .map(|doc| doc_to_hit(doc, false))
                .collect::<Result<Vec<_>, _>>()
        })
        .await
        .map_err(|error| {
            ServiceError::named("ZvecError", format!("fetch task failed: {error}"))
        })??;
        Ok(serde_json::to_value(hits).unwrap_or(Value::Null))
    }

    pub async fn delete_docs(&self, input: IdsInput) -> Result<Value, ServiceError> {
        self.ensure_enabled()?;
        if input.ids.is_empty() {
            return Err(ServiceError::invalid_params("ids must not be empty"));
        }
        let collection = self.existing_collection(&input.collection)?;
        let ids = input.ids.clone();
        let deleted = tokio::task::spawn_blocking(move || -> Result<u64, ServiceError> {
            let pks: Vec<&str> = ids.iter().map(String::as_str).collect();
            let result = collection.delete(&pks).map_err(collections::zvec_error)?;
            Ok(result.success_count)
        })
        .await
        .map_err(|error| {
            ServiceError::named("ZvecError", format!("delete task failed: {error}"))
        })??;
        self.publish("zvec-docs-deleted");
        Ok(json!({ "deleted": deleted }))
    }

    pub async fn stats(&self, input: CollectionRefInput) -> Result<Value, ServiceError> {
        self.ensure_enabled()?;
        let collection = self.existing_collection(&input.name)?;
        let summary = collection_summary(&self.root, &input.name, &collection)?;
        Ok(serde_json::to_value(summary).unwrap_or(Value::Null))
    }

    /// Indexing entry used by the workspace/session auto-indexers (milestone 4) and
    /// available to tests. Embeds + upserts in one call; returns the upsert count.
    pub async fn index_documents(
        &self,
        collection: &str,
        documents: Vec<crate::handoff::DocumentInput>,
    ) -> Result<u64, ServiceError> {
        let value = self
            .upsert(UpsertInput {
                collection: collection.to_string(),
                documents,
            })
            .await?;
        Ok(value.get("upserted").and_then(|v| v.as_u64()).unwrap_or(0))
    }
}

/// Reads the zvec flags from the app settings document (the same file
/// `SettingService` owns); missing file/keys fall back to the defaults. The
/// composition root wraps this in a `ConfigSource` closure so every operation
/// sees the current settings without a service dependency cycle.
pub fn runtime_config_from_settings_file(path: &std::path::Path) -> ZvecRuntimeConfig {
    let read_flag = |value: &Option<Value>, key: &str, default: bool| -> bool {
        value
            .as_ref()
            .and_then(|value| value.get(key))
            .and_then(|flag| flag.as_bool())
            .unwrap_or(default)
    };
    let parsed = std::fs::read(path)
        .ok()
        .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok());
    ZvecRuntimeConfig {
        enabled: read_flag(&parsed, "zvecEnabled", true),
        auto_index_workspace_files: read_flag(&parsed, "zvecAutoIndexWorkspaceFiles", true),
        auto_index_sessions: read_flag(&parsed, "zvecAutoIndexSessions", true),
    }
}

fn clamp_top_k(top_k: u32) -> u32 {
    top_k.clamp(1, 100)
}

/// zvec is a process-global embedded engine; initialize once, honestly.
fn ensure_zvec_initialized() {
    if !zvec_rust::is_initialized() {
        if let Err(error) = zvec_rust::initialize(None) {
            // Initialization failures surface on the first real operation instead of
            // panicking during composition; the message is carried on the error.
            eprintln!("zvec initialize failed: {}", error.message);
        }
    }
}

/// Convenience entry used by the auto-indexers (milestone 4): embeds + upserts and
/// returns the upsert count.

#[async_trait]
impl Channel for ZvecService {
    async fn call(
        &self,
        _ctx: &ChannelContext,
        command: &str,
        args: Vec<WireValue>,
        _cancel: CancelToken,
    ) -> Result<WireValue, ChannelFailure> {
        let args = ServiceArgs::new(args);
        let result: Result<Value, ServiceError> = match command {
            "getStatus" => self.get_status().await,
            "createCollection" => {
                let input = args.required_typed::<CreateCollectionInput>(0, "input")?;
                self.create_collection(input).await
            }
            "listCollections" => self.list_collections().await,
            "describeCollection" => {
                let input = args.required_typed::<CollectionRefInput>(0, "input")?;
                self.describe_collection(input).await
            }
            "dropCollection" => {
                let input = args.required_typed::<CollectionRefInput>(0, "input")?;
                self.drop_collection(input).await
            }
            "upsert" => {
                let input = args.required_typed::<UpsertInput>(0, "input")?;
                self.upsert(input).await
            }
            "search" => {
                let input = args.required_typed::<SearchInput>(0, "input")?;
                self.search(input).await
            }
            "fts" => {
                let input = args.required_typed::<SearchInput>(0, "input")?;
                self.fts(input).await
            }
            "hybrid" => {
                let input = args.required_typed::<SearchInput>(0, "input")?;
                self.hybrid(input).await
            }
            "fetch" => {
                let input = args.required_typed::<IdsInput>(0, "input")?;
                self.fetch(input).await
            }
            "deleteDocs" => {
                let input = args.required_typed::<IdsInput>(0, "input")?;
                self.delete_docs(input).await
            }
            "stats" => {
                let input = args.required_typed::<CollectionRefInput>(0, "input")?;
                self.stats(input).await
            }
            other => return Err(ChannelFailure::method_not_found(other)),
        };
        result.map(WireValue::Json).map_err(Into::into)
    }

    async fn listen(
        &self,
        _ctx: &ChannelContext,
        event: &str,
        _arg: WireValue,
    ) -> Result<EventSubscription, ChannelFailure> {
        match event {
            "onDidChange" => Ok(EventSubscription::from_broadcast(self.events.subscribe())),
            other => Err(ChannelFailure::event_not_found(other)),
        }
    }
}
