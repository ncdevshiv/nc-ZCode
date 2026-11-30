//! Opt-in smoke test for the real EmbeddingGemma path (downloads the pinned
//! ~310MB int8 ONNX + tokenizer into the production cache on first run).
//! Run: cargo test -p nc-code-services-zvec --test embeddinggemma_smoke -- --ignored

use std::sync::Arc;

use nc_code_service_core::AppPaths;
use nc_code_services_zvec::embedding::embeddinggemma::EmbeddingGemmaEmbedder;
use nc_code_services_zvec::embedding::model_store;
use nc_code_services_zvec::TextEmbedder;

#[test]
fn embeddinggemma_real_model_smoke() {
    let paths = AppPaths::from_env();
    let dir = paths
        .nc_code_data_root()
        .join("models")
        .join(model_store::MODEL_ID);
    let embedder = Arc::new(EmbeddingGemmaEmbedder::new(dir));
    tokio::runtime::Runtime::new()
        .expect("runtime")
        .block_on(async move {
            embedder.ensure_loaded().await.expect("model load");
            let query = embedder
                .embed_query("how do I fix a rust compile error".to_string())
                .await
                .expect("embed query");
            let docs = embedder
                .embed(vec![
                    "rustc reports that the trait bound is not satisfied".to_string(),
                    "my cat sleeps on the keyboard every afternoon".to_string(),
                ])
                .await
                .expect("embed documents");
            assert_eq!(query.len(), 768);
            assert_eq!(docs.len(), 2);
            let dot =
                |a: &[f32], b: &[f32]| -> f32 { a.iter().zip(b.iter()).map(|(x, y)| x * y).sum() };
            assert!(
                dot(&query, &docs[0]) > dot(&query, &docs[1]),
                "the rust answer must be more similar than the cat text"
            );
        });
}
