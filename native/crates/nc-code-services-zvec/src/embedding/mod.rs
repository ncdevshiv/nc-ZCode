//! Text-embedding abstraction for the zvec service.
//!
//! The service depends only on this trait; the production implementation
//! (`embeddinggemma`, milestone 2) runs Google EmbeddingGemma-300M locally via ONNX.
//! Tests and non-desktop fallbacks use `DeterministicEmbedder`, which is a real
//! implementation of the trait (hash-based lexical vectors), not a mock of the
//! service logic.

pub mod embeddinggemma;
pub mod model_store;

use std::sync::Arc;

use async_trait::async_trait;
use nc_code_service_core::ServiceError;

/// Failure reason for embedding backends; surfaced verbatim to callers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbedderError(pub String);

impl From<EmbedderError> for ServiceError {
    fn from(error: EmbedderError) -> Self {
        ServiceError::named("EmbedderError", error.0)
    }
}

/// Embedder availability for `getStatus`; failures are facts, never hidden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmbedderStatus {
    Ready,
    Unavailable { reason: String },
}

impl EmbedderStatus {
    pub fn is_ready(&self) -> bool {
        matches!(self, EmbedderStatus::Ready)
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            EmbedderStatus::Ready => None,
            EmbedderStatus::Unavailable { reason } => Some(reason),
        }
    }
}

#[async_trait]
pub trait TextEmbedder: Send + Sync {
    /// Model identifier reported in `getStatus` (e.g. `embeddinggemma-300m`).
    fn model_id(&self) -> &str;

    /// Output vector dimension; collection schemas are created with this.
    fn dimension(&self) -> u32;

    /// Current availability; must not block.
    fn status(&self) -> EmbedderStatus;

    /// Embeds each text; the returned vectors are L2-normalized and ordered like
    /// the input. Implementations may be expensive (model inference) — callers
    /// batch. Documents are embedded with the document task prompt.
    async fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, EmbedderError>;

    /// Embeds a search query with the query task prompt (models that distinguish
    /// query vs document roles get better retrieval).
    async fn embed_query(&self, text: String) -> Result<Vec<f32>, EmbedderError> {
        Ok(self.embed(vec![text]).await?.pop().unwrap_or_default())
    }
}

/// Deterministic lexical embedder: hashed character-bigram counts, L2-normalized.
/// Same text → same vector; different texts with shared bigrams → correlated
/// vectors, which is enough to exercise vector search end-to-end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeterministicEmbedder {
    dimension: u32,
}

impl DeterministicEmbedder {
    pub fn new(dimension: u32) -> Self {
        Self {
            dimension: dimension.max(8),
        }
    }

    /// Public so tests and the workspace indexer can assert on vector math.
    pub fn compute_vector(text: &str, dimension: usize) -> Vec<f32> {
        let mut counts = vec![0u64; dimension];
        let lower = text.to_lowercase();
        let chars: Vec<char> = lower.chars().collect();
        for pair in chars.windows(2) {
            let mut hash: u64 = 5_381;
            for byte in [pair[0] as u64, pair[1] as u64] {
                hash = hash.wrapping_mul(33).wrapping_add(byte);
            }
            counts[(hash as usize) % dimension] += 1;
        }
        // Single characters too, so very short texts still produce a vector.
        for ch in chars {
            let mut hash: u64 = 5_381;
            hash = hash.wrapping_mul(33).wrapping_add(ch as u64);
            counts[(hash as usize) % dimension] += 1;
        }
        let norm: f64 = counts
            .iter()
            .map(|c| (*c as f64) * (*c as f64))
            .sum::<f64>()
            .sqrt();
        if norm == 0.0 {
            vec![0.0; dimension]
        } else {
            counts
                .into_iter()
                .map(|c| (c as f64 / norm) as f32)
                .collect()
        }
    }
}

#[async_trait]
impl TextEmbedder for DeterministicEmbedder {
    fn model_id(&self) -> &str {
        "deterministic-lexical-v1"
    }

    fn dimension(&self) -> u32 {
        self.dimension
    }

    fn status(&self) -> EmbedderStatus {
        EmbedderStatus::Ready
    }

    async fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, EmbedderError> {
        Ok(texts
            .iter()
            .map(|text| Self::compute_vector(text, self.dimension as usize))
            .collect())
    }
}

/// Convenience alias used by the service and the host tool.
pub type SharedEmbedder = Arc<dyn TextEmbedder>;
