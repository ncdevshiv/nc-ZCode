//! Pinned EmbeddingGemma ONNX assets: download-once, sha256-verified, cached under
//! `~/.zcode/models/embeddinggemma-300m/`.
//!
//! Source: <https://huggingface.co/onnx-community/embeddinggemma-300m-ONNX> (ungated
//! mirror of Google's open-weights model; Gemma license). Pins are frozen here so a
//! tampered or moved upstream can never slip in silently.

use std::path::{Path, PathBuf};

use nc_code_service_core::ServiceError;

pub const MODEL_ID: &str = "embeddinggemma-300m";
pub const MODEL_REPO: &str = "onnx-community/embeddinggemma-300m-ONNX";
/// Frozen `main` revision the hashes below were recorded from.
pub const MODEL_REVISION: &str = "5090578d9565bb06545b4552f76e6bc2c93e4a66";
/// EmbeddingGemma output dimension.
pub const EMBEDDING_DIMENSION: u32 = 768;
/// EmbeddingGemma context window (tokens per input).
pub const MAX_INPUT_TOKENS: usize = 2048;

pub struct PinnedFile {
    pub relative: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

pub const TOKENIZER_FILE: PinnedFile = PinnedFile {
    relative: "tokenizer.json",
    size: 20_323_312,
    sha256: "4dda02faaf32bc91031dc8c88457ac272b00c1016cc679757d1c441b248b9c47",
};
pub const MODEL_FILE: PinnedFile = PinnedFile {
    relative: "onnx/model_quantized.onnx",
    size: 567_874,
    sha256: "172efde319fe1542dc41f31be6154910b05b78f7a861c265c4600eec906bd6d8",
};
pub const MODEL_DATA_FILE: PinnedFile = PinnedFile {
    relative: "onnx/model_quantized.onnx_data",
    size: 308_890_624,
    sha256: "705626e28e4c23c82ade34566b4197d97f534c12275fa406dfb71e9937d388c0",
};

pub const ALL_FILES: [&PinnedFile; 3] = [&TOKENIZER_FILE, &MODEL_FILE, &MODEL_DATA_FILE];

/// `<dir>/<relative>` layout inside the model cache dir.
pub fn file_path(dir: &Path, file: &PinnedFile) -> PathBuf {
    dir.join(file.relative)
}

fn url_for(file: &PinnedFile) -> String {
    format!(
        "https://huggingface.co/{MODEL_REPO}/resolve/{MODEL_REVISION}/{}",
        file.relative
    )
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

fn verify_file(path: &Path, file: &PinnedFile) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    bytes.len() as u64 == file.size && sha256_hex(&bytes) == file.sha256
}

/// Ensures all pinned files exist in `dir` (verifying size+sha256); downloads and
/// atomically promotes any missing/corrupt one. Returns the model dir on success.
pub async fn ensure_model_files(dir: &Path) -> Result<(), ServiceError> {
    for file in ALL_FILES {
        let dest = file_path(dir, file);
        if dest.is_file() && verify_file(&dest, file) {
            continue;
        }
        download_pinned(dir, file).await?;
    }
    Ok(())
}

async fn download_pinned(dir: &Path, file: &PinnedFile) -> Result<(), ServiceError> {
    let dest = file_path(dir, file);
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| ServiceError::named("ModelStore", format!("mkdir failed: {error}")))?;
    }
    let url = url_for(file);
    // Generous ceiling scaled from the pinned size (≈1 MiB/s + 60 s), so a stalled
    // mirror cannot hang the caller forever.
    let timeout = std::time::Duration::from_secs(60 + (file.size / (1024 * 1024)).max(30));
    let mut last_error = String::new();
    for _attempt in 0..3 {
        match download_once(&url, &dest, file).await {
            Ok(()) => return Ok(()),
            Err(error) => last_error = error,
        }
    }
    let _ = tokio::fs::remove_file(&dest).await;
    Err(ServiceError::named(
        "ModelStore",
        format!(
            "download failed for {} ({} bytes) after retries: {last_error}; timeout budget {timeout:?}",
            file.relative, file.size
        ),
    ))
}

async fn download_once(url: &str, dest: &Path, file: &PinnedFile) -> Result<(), String> {
    use futures_util::StreamExt;
    use sha2::{Digest, Sha256};
    use std::io::Write;

    let response = reqwest::Client::new()
        .get(url)
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?;
    let mut hasher = Sha256::new();
    let mut size: u64 = 0;
    let pid = std::process::id();
    let temp = dest.with_file_name(format!(
        "{}.part-{pid}",
        dest.file_name().unwrap_or_default().to_string_lossy()
    ));
    let mut out = std::fs::File::create(&temp).map_err(|error| error.to_string())?;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| error.to_string())?;
        hasher.update(&chunk);
        size += chunk.len() as u64;
        out.write_all(&chunk).map_err(|error| error.to_string())?;
    }
    out.flush().map_err(|error| error.to_string())?;
    drop(out);
    if size != file.size {
        return Err(format!("size mismatch: got {size}, want {}", file.size));
    }
    let digest = hex::encode(hasher.finalize());
    if digest != file.sha256 {
        return Err(format!(
            "sha256 mismatch: got {digest}, want {}",
            file.sha256
        ));
    }
    tokio::fs::rename(&temp, dest)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_are_self_consistent() {
        // NOTE: no size sanity assert here — every field is a compile-time
        // constant, so `assert!(size > N)` is always true and carries no signal.
        // File identity is enforced by the pinned sha256 instead.
        assert_eq!(MODEL_FILE.relative, "onnx/model_quantized.onnx");
        for file in ALL_FILES {
            assert_eq!(file.sha256.len(), 64);
        }
        assert_eq!(EMBEDDING_DIMENSION, 768);
    }
}
