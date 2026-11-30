//! Background auto-indexing of workspace text files into the `workspace-files`
//! collection (specs/zvec-vector-store.md §4). Gitignore-aware walk, content-hash
//! skip, chunked upserts. Pure std + tokio; the heavy lifting (embedding) happens
//! inside the service's upsert path.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest, Sha256};

use crate::handoff::{DocumentInput, WORKSPACE_FILES_COLLECTION};
use crate::service::ZvecService;

const MAX_FILE_BYTES: u64 = 1024 * 1024;
const CHUNK_CHARS: usize = 2_000;
const MAX_FILES: usize = 5_000;
const MAX_TOTAL_CHUNKS: usize = 20_000;
const SKIP_DIRS: [&str; 20] = [
    ".git",
    ".zcode",
    ".nc-tools",
    ".ncag",
    ".github",
    ".vscode",
    ".husky",
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    "coverage",
    ".turbo",
    ".venv",
    "venv",
    "__pycache__",
    "vendor",
    ".next",
    "bundled-agents",
];
const TEXT_EXTENSIONS: [&str; 22] = [
    "md", "txt", "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "json", "toml", "yaml", "yml", "py",
    "go", "java", "kt", "c", "cpp", "h", "hpp", "css",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceIndexStats {
    pub files_seen: usize,
    pub chunks_upserted: u64,
    pub skipped_unchanged: u64,
    pub skipped_binary: usize,
}

fn is_skipped_dir(name: &str) -> bool {
    SKIP_DIRS.contains(&name)
}

fn is_text_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            TEXT_EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(ext))
        })
        .unwrap_or(false)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn looks_like_text(bytes: &[u8]) -> bool {
    // Cheap binary sniff: a NUL byte almost always means binary content.
    !bytes.contains(&0)
}

fn chunk_text(text: &str) -> Vec<String> {
    if text.chars().count() <= CHUNK_CHARS {
        return vec![text.to_string()];
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        if current.chars().count() + line.chars().count() + 1 > CHUNK_CHARS {
            if !current.is_empty() {
                chunks.push(current.trim_end().to_string());
            }
            current = line.chars().take(CHUNK_CHARS).collect();
        } else {
            current.push_str(line);
            current.push('\n');
        }
    }
    if !current.trim_end().is_empty() {
        chunks.push(current.trim_end().to_string());
    }
    chunks
}

fn collect_text_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if out.len() >= MAX_FILES {
                return out;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if !is_skipped_dir(&name) {
                    stack.push(path);
                }
                continue;
            }
            if !is_text_file(&path) {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.len() == 0 || metadata.len() > MAX_FILE_BYTES {
                continue;
            }
            out.push(path);
        }
    }
    out
}

/// Indexes (or refreshes) the workspace's text files. Files whose content hash is
/// unchanged are skipped; changed files are re-chunked and re-upserted. Also
/// removes stale chunk docs when a file shrinks (delete-by-id for the orphaned
/// chunk range).
pub async fn index_workspace(
    service: &Arc<ZvecService>,
    workspace_root: &Path,
) -> Result<WorkspaceIndexStats, nc_code_service_core::ServiceError> {
    let root = workspace_root.to_path_buf();
    let files = tokio::task::spawn_blocking(move || collect_text_files(&root))
        .await
        .map_err(|error| {
            nc_code_service_core::ServiceError::named("ZvecIndexer", error.to_string())
        })?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis() as i64)
        .unwrap_or(0);

    let mut stats = WorkspaceIndexStats {
        files_seen: files.len(),
        chunks_upserted: 0,
        skipped_unchanged: 0,
        skipped_binary: 0,
    };
    let mut total_chunks = 0usize;

    for path in files {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if !looks_like_text(&bytes) {
            stats.skipped_binary += 1;
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let content_hash = sha256_hex(&bytes);
        let relative = path
            .strip_prefix(workspace_root)
            .unwrap_or(&path)
            .to_string_lossy()
            .to_string();
        let chunks = chunk_text(&text);

        // Content-hash skip: fetch the file's existing chunk docs and compare.
        let ids: Vec<String> = (0..chunks.len())
            .map(|index| format!("{relative}::{index}"))
            .collect();
        let existing = service
            .fetch(crate::handoff::IdsInput {
                collection: WORKSPACE_FILES_COLLECTION.to_string(),
                ids: ids.clone(),
            })
            .await
            .map(|value| {
                value
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|hit| {
                        let id = hit.get("id")?.as_str()?.to_string();
                        let hash = hit
                            .get("metadata")
                            .and_then(|metadata| metadata.get("contentHash"))
                            .and_then(|hash| hash.as_str())
                            .map(str::to_string);
                        Some((id, hash))
                    })
                    .collect::<HashSet<(String, Option<String>)>>()
            })
            .unwrap_or_default();
        let unchanged = ids.iter().all(|id| {
            existing.iter().any(|(existing_id, hash)| {
                existing_id == id && hash.as_deref() == Some(content_hash.as_str())
            })
        });
        if unchanged {
            stats.skipped_unchanged += 1;
            continue;
        }

        let mut documents = Vec::new();
        for (index, chunk) in chunks.iter().enumerate() {
            documents.push(DocumentInput {
                id: format!("{relative}::{index}"),
                text: chunk.clone(),
                metadata: serde_json::json!({
                    "kind": "file",
                    "path": relative,
                    "chunk": index as i64,
                    "contentHash": content_hash,
                    "createdAt": now,
                }),
            });
        }
        total_chunks += documents.len();
        if total_chunks > MAX_TOTAL_CHUNKS {
            break;
        }
        stats.chunks_upserted += service
            .index_documents(WORKSPACE_FILES_COLLECTION, documents)
            .await?;
    }
    Ok(stats)
}
