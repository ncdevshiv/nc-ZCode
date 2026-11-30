//! `zvec` channel — local vector store service over [zvec-rust] with self-hosted
//! text embeddings (Google EmbeddingGemma via ONNX; see `embedding/`).
//!
//! Product rules, wire contract and acceptance scenarios:
//! `specs/zvec-vector-store.md`.

pub mod collections;
pub mod embedding;
pub mod handoff;
pub mod indexer;
pub mod service;

pub use embedding::{DeterministicEmbedder, EmbedderStatus, TextEmbedder};
pub use service::{runtime_config_from_settings_file, ZvecRuntimeConfig, ZvecService};
