//! Production embedder: Google EmbeddingGemma-300M running locally via ONNX Runtime.
//!
//! Weights: pinned int8 ONNX export (see `model_store`), inference on CPU, mean
//! pooling over token embeddings + L2 normalization. Queries and documents are
//! embedded with the model card's task prompts so they land in the same space.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use tokenizers::Tokenizer;

use super::model_store;
use super::{EmbedderError, EmbedderStatus, TextEmbedder};

struct Loaded {
    session: ort::session::Session,
    tokenizer: Tokenizer,
}

struct Inner {
    /// `None` until the first successful load; failures are recorded in `error`.
    model: Option<Arc<Mutex<Loaded>>>,
    error: Option<String>,
}

pub struct EmbeddingGemmaEmbedder {
    model_dir: PathBuf,
    dimension: u32,
    inner: Mutex<Inner>,
}

impl EmbeddingGemmaEmbedder {
    /// `model_dir` is the cache dir that holds (or will hold) the pinned assets.
    pub fn new(model_dir: PathBuf) -> Self {
        Self {
            model_dir,
            dimension: model_store::EMBEDDING_DIMENSION,
            inner: Mutex::new(Inner {
                model: None,
                error: None,
            }),
        }
    }

    /// Downloads (once) and loads the model. Safe to call repeatedly.
    pub async fn ensure_loaded(&self) -> Result<(), EmbedderError> {
        {
            let inner = self.inner.lock().expect("embedder lock");
            if inner.model.is_some() {
                return Ok(());
            }
            if let Some(error) = &inner.error {
                return Err(EmbedderError(error.clone()));
            }
        }
        let model_dir = self.model_dir.clone();
        let loaded = tokio::task::spawn_blocking(move || load_model(&model_dir))
            .await
            .map_err(|error| EmbedderError(format!("model load task failed: {error}")))?
            .map_err(|error| {
                let mut inner = self.inner.lock().expect("embedder lock");
                inner.error = Some(error.clone());
                EmbedderError(error)
            })?;
        let mut inner = self.inner.lock().expect("embedder lock");
        inner.model = Some(Arc::new(Mutex::new(loaded)));
        inner.error = None;
        Ok(())
    }

    fn format_query(text: &str) -> String {
        format!("task: search result | query: {text}")
    }

    fn format_document(text: &str) -> String {
        format!("title: none | text: {text}")
    }

    async fn embed_one(&self, text: String) -> Result<Vec<f32>, EmbedderError> {
        self.ensure_loaded().await?;
        let loaded = {
            let inner = self.inner.lock().expect("embedder lock");
            inner
                .model
                .clone()
                .ok_or_else(|| EmbedderError("model not loaded".to_string()))?
        };
        let clipped = clip_to_token_budget(&text, model_store::MAX_INPUT_TOKENS);
        tokio::task::spawn_blocking(move || {
            let mut model = loaded.lock().expect("model lock");
            let Loaded { session, tokenizer } = &mut *model;
            run_inference(session, tokenizer, &clipped)
        })
        .await
        .map_err(|error| EmbedderError(format!("inference task failed: {error}")))?
        .map_err(EmbedderError)
    }
}

#[async_trait]
impl TextEmbedder for EmbeddingGemmaEmbedder {
    fn model_id(&self) -> &str {
        model_store::MODEL_ID
    }

    fn dimension(&self) -> u32 {
        self.dimension
    }

    fn status(&self) -> EmbedderStatus {
        let inner = self.inner.lock().expect("embedder lock");
        if inner.model.is_some() {
            EmbedderStatus::Ready
        } else if let Some(error) = &inner.error {
            EmbedderStatus::Unavailable {
                reason: error.clone(),
            }
        } else if model_files_present(&self.model_dir) {
            EmbedderStatus::Ready
        } else {
            EmbedderStatus::Unavailable {
                reason: "model files not downloaded yet".to_string(),
            }
        }
    }

    async fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, EmbedderError> {
        let mut out = Vec::with_capacity(texts.len());
        for text in texts {
            out.push(self.embed_one(Self::format_document(&text)).await?);
        }
        Ok(out)
    }

    async fn embed_query(&self, text: String) -> Result<Vec<f32>, EmbedderError> {
        self.embed_one(Self::format_query(&text)).await
    }
}

/// Shared constructor used by the composition root.
pub fn new_embedder(model_dir: PathBuf) -> Arc<EmbeddingGemmaEmbedder> {
    Arc::new(EmbeddingGemmaEmbedder::new(model_dir))
}

fn model_files_present(dir: &Path) -> bool {
    model_store::ALL_FILES
        .iter()
        .all(|file| model_store::file_path(dir, file).is_file())
}

fn clip_to_token_budget(text: &str, max_tokens: usize) -> String {
    // Char-based pre-clip (tokenizer truncation is applied per encoding); the
    // prompt wrapper costs a few tokens, so keep a safety margin.
    let max_chars = max_tokens.saturating_sub(16) * 3;
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        text.chars().take(max_chars).collect()
    }
}

fn load_model(model_dir: &Path) -> Result<Loaded, String> {
    // Downloads are verified against frozen sha256 pins; a corrupt cache is
    // re-downloaded, never trusted.
    download_assets_blocking(model_dir)?;
    let tokenizer_path = model_store::file_path(model_dir, &model_store::TOKENIZER_FILE);
    let model_path = model_store::file_path(model_dir, &model_store::MODEL_FILE);
    let tokenizer = Tokenizer::from_file(&tokenizer_path).map_err(|error| error.to_string())?;
    let environment = ort_environment()?;
    let session = ort::session::Session::builder(environment)
        .map_err(|error| error.to_string())?
        .with_optimization_level(ort::session::builder::GraphOptimizationLevel::Level3)
        .map_err(|error| error.to_string())?
        .commit_from_file(&model_path)
        .map_err(|error| error.to_string())?;
    Ok(Loaded { session, tokenizer })
}

/// ONNX Runtime allows exactly one environment per process; share it.
fn ort_environment() -> Result<&'static ort::environment::Environment, String> {
    static ENV: std::sync::OnceLock<ort::environment::Environment> = std::sync::OnceLock::new();
    if let Some(environment) = ENV.get() {
        return Ok(environment);
    }
    let environment = ort::init().build().map_err(|error| error.to_string())?;
    let _ = ENV.set(environment);
    ENV.get()
        .ok_or_else(|| "ort environment missing".to_string())
}

fn download_assets_blocking(model_dir: &Path) -> Result<(), String> {
    let runtime = tokio::runtime::Handle::try_current()
        .map_err(|_| "no tokio runtime for model download".to_string())?;
    // Bridge the blocking context to the async downloader.
    runtime
        .block_on(async move { model_store::ensure_model_files(model_dir).await })
        .map_err(|error| error.message)
}

/// Runs one forward pass and returns the pooled, L2-normalized embedding.
fn run_inference(
    session: &mut ort::session::Session,
    tokenizer: &Tokenizer,
    text: &str,
) -> Result<Vec<f32>, String> {
    use ort::value::Value;

    let encoding = tokenizer
        .encode(text, true)
        .map_err(|error| error.to_string())?;
    let mut ids: Vec<i64> = encoding.get_ids().iter().map(|&id| id as i64).collect();
    let mut mask: Vec<i64> = encoding
        .get_attention_mask()
        .iter()
        .map(|&m| m as i64)
        .collect();
    if ids.is_empty() {
        ids.push(0);
        mask.push(0);
    }
    let seq = ids.len() as i64;

    let mut inputs = ort::inputs!["input_ids" => Value::from_array(([1i64, seq], ids))
        .map_err(|error| error.to_string())?];
    if session
        .inputs()
        .iter()
        .any(|outlet| outlet.name() == "attention_mask")
    {
        inputs.push((
            "attention_mask".to_string().into(),
            Value::from_array(([1i64, seq], mask.clone()))
                .map_err(|error| error.to_string())?
                .into(),
        ));
    }
    if session
        .inputs()
        .iter()
        .any(|outlet| outlet.name() == "token_type_ids")
    {
        let types = vec![0i64; mask.len()];
        inputs.push((
            "token_type_ids".to_string().into(),
            Value::from_array(([1i64, seq], types))
                .map_err(|error| error.to_string())?
                .into(),
        ));
    }

    // Output name must be read before `run` (the run result borrows the session).
    let output_name = session
        .outputs()
        .first()
        .map(|outlet| outlet.name().to_string())
        .ok_or_else(|| "model produced no outputs".to_string())?;

    let outputs = session.run(inputs).map_err(|error| error.to_string())?;
    let output = outputs
        .get(output_name.as_str())
        .ok_or_else(|| format!("model output {output_name} missing"))?;
    let (shape, data) = output
        .try_extract_tensor::<f32>()
        .map_err(|error| error.to_string())?;

    // Token-level output [1, seq, hidden] → masked mean pooling; an already-pooled
    // output ([1, hidden]) is used as-is.
    let hidden = if shape.len() == 3 {
        shape[2] as usize
    } else {
        shape.last().copied().unwrap_or(0) as usize
    };
    let pooled = if shape.len() == 3 && shape[1] as usize == mask.len() {
        let mut acc = vec![0f32; hidden];
        let mut count = 0f32;
        for (token, active) in mask.iter().enumerate() {
            if *active <= 0 {
                continue;
            }
            let base = token * hidden;
            for (index, slot) in acc.iter_mut().enumerate() {
                *slot += data[base + index];
            }
            count += 1.0;
        }
        if count > 0.0 {
            for slot in &mut acc {
                *slot /= count;
            }
        }
        acc
    } else {
        data.iter().copied().take(hidden).collect()
    };
    Ok(l2_normalize(pooled))
}

fn l2_normalize(mut vector: Vec<f32>) -> Vec<f32> {
    let norm: f32 = vector.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 0.0 {
        for value in &mut vector {
            *value /= norm;
        }
    }
    vector
}
