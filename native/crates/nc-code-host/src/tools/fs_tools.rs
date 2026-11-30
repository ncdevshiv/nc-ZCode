//! Read / Write / Edit：workspace 路径策略 + read-before-edit 状态。
//!
//! 对齐 TS 行为子集：Read 行号输出 + 截断；Write 创建/覆盖 + 体积上限；
//! Edit 精确串替换且要求 old_string 唯一命中；三者都不得逃逸 workspace 根
//! （路径穿越是外部输入边界，必须挡）。readFileState 登记使 Edit 前必须读过
//! 该文件（防盲改）。
use super::{
    optional_string, optional_u64, require_string, string_schema, Tool, ToolContext, ToolContract,
    ToolError, ToolErrorCode,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;
const DEFAULT_READ_LINES: usize = 2000;
const DEFAULT_READ_LINE_CHARS: usize = 2000;
const MAX_WRITE_BYTES: usize = 8 * 1024 * 1024;
/// TS `contracts/tools/read.ts` 的体积上限：256 KiB（对齐后 Rust Read 与 TS 同界）。
const READ_MAX_FILE_SIZE_BYTES: u64 = 256 * 1024;
/// TS `contracts/tools/read-pdf.ts` native PDF limit (whole-PDF read).
const READ_PDF_NATIVE_MAX_INPUT_BYTES: u64 = 20 * 1024 * 1024;

// ============================================================================
// 文件读取缓存（消除重复 Read 的浪费）
//
// 模型在一个会话里经常反复 Read 同一批文件（read-before-edit 校验、跨轮回顾、
// 批量读撞车）。这里按 (绝对路径 → mtime + size) 做进程级 memoization：
// 命中时省掉磁盘读 + UTF-8 解析；mtime/size 任一变化即视为失效重新读。
// Write / Edit / editMany 落盘成功后显式失效，避免同 tick 写入的粒度风险。
// ============================================================================

const READ_CACHE_CAPACITY: usize = 512;

struct CachedFileRead {
    mtime: SystemTime,
    size: u64,
    content: String,
}

fn read_cache() -> &'static Mutex<HashMap<PathBuf, CachedFileRead>> {
    static READ_CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedFileRead>>> = OnceLock::new();
    READ_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 读取 workspace 文件，返回 (内容, 是否缓存命中)。
fn read_cached(path: &Path) -> std::io::Result<(String, bool)> {
    let metadata = std::fs::metadata(path)?;
    let mtime = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    let size = metadata.len();
    if let Ok(map) = read_cache().lock() {
        if let Some(entry) = map.get(path) {
            if entry.mtime == mtime && entry.size == size {
                return Ok((entry.content.clone(), true));
            }
        }
    }
    let content = std::fs::read_to_string(path)?;
    if let Ok(mut map) = read_cache().lock() {
        // 简单容量保护：超限整体清空（读缓存的收益主要来自热点文件，重建也快）。
        if map.len() >= READ_CACHE_CAPACITY {
            map.clear();
        }
        map.insert(
            path.to_path_buf(),
            CachedFileRead {
                mtime,
                size,
                content: content.clone(),
            },
        );
    }
    Ok((content, false))
}

/// 文件落盘后失效对应缓存项（Write / Edit / editMany 共用）。
fn invalidate_read_cache(path: &Path) {
    if let Ok(mut map) = read_cache().lock() {
        map.remove(path);
    }
}

/// 解析并校验 workspace 内的路径：拒绝 `..` 逃逸与非 workspace 绝对路径。
/// canonicalize 前的词法校验 + canonicalize 后的前缀校验双闸。
pub fn resolve_workspace_path(ctx: &ToolContext, raw: &str) -> Result<PathBuf, ToolError> {
    let path = Path::new(raw);
    if path.is_absolute() {
        return Err(ToolError::new(
            ToolErrorCode::PathEscapesWorkspace,
            format!("absolute paths are not allowed: {raw}"),
        ));
    }
    let mut current = ctx.workspace_root.clone();
    for component in path.components() {
        match component {
            std::path::Component::Normal(part) => current.push(part),
            std::path::Component::CurDir => {}
            _ => {
                return Err(ToolError::new(
                    ToolErrorCode::PathEscapesWorkspace,
                    format!("path escapes workspace: {raw}"),
                ))
            }
        }
    }
    let canonical_root = ctx
        .workspace_root
        .canonicalize()
        .unwrap_or_else(|_| ctx.workspace_root.clone());
    // 目标可能尚不存在（Write/Edit 新建）：校验最长存在前缀。
    let mut probe = current.clone();
    loop {
        if probe.exists() {
            let canonical = probe.canonicalize().unwrap_or(probe.clone());
            if !canonical.starts_with(&canonical_root) {
                return Err(ToolError::new(
                    ToolErrorCode::PathEscapesWorkspace,
                    format!("path resolves outside workspace: {raw}"),
                ));
            }
            break;
        }
        if !probe.pop() {
            break;
        }
    }
    Ok(current)
}
fn check_cancelled(ctx: &ToolContext) -> Result<(), ToolError> {
    if ctx.is_cancelled() {
        return Err(ToolError::new(ToolErrorCode::Cancelled, "turn cancelled"));
    }
    Ok(())
}
pub struct ReadTool;
impl Tool for ReadTool {
    fn contract(&self) -> ToolContract {
        ToolContract {
            name: "Read".to_string(),
            description: "Read a file from the workspace. Text files return line-numbered content; supports offset/limit. PDFs (no `pages`) return a native base64 payload when within size limits (poppler `pdfinfo` page count > 10 fails closed asking for `pages`); `pages` renders PDF pages via poppler `pdftoppm` + image resize (max 20 pages/request, 1-indexed). Requires poppler-utils for `pages` and for the native page-count gate.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "file_path": string_schema("The absolute/relative path to the file to read"),
                    "paths": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": 50, "description": "Batch mode: read 1-50 files in one call. Each entry is a workspace-relative path. Returns a JSON array of {filePath, content?, error?}; per-file failures do not abort the batch."},
                    "range": {"type": "object", "description": "Byte-range read (mutually exclusive with offset/limit/pages): {start, end} 0-based, end exclusive. Non-UTF-8 slices return base64.", "properties": {"start": {"type": "integer", "minimum": 0}, "end": {"type": "integer", "minimum": 1}}, "required": ["start", "end"], "additionalProperties": false},
                    "offset": {"type": "integer", "description": "The line number to start reading from (text files)"},
                    "limit": {"type": "integer", "description": "The number of lines to read (text files)"},
                    "pages": {"type": "string", "description": "Page range for PDF files, e.g. \"1-5\", \"3\", \"10-20\" (1-indexed, max 20 pages/request). Renders pages via pdftoppm. Omit for native whole-PDF read."}
                },
                "required": [],
                "additionalProperties": false
            }),
            read_only: true,
            destructive: false,
            concurrent_safe: true,
            side_effect_scope: super::SCOPE_NONE,
            timeout_ms: super::read_pdf::READ_PDF_TOOL_TIMEOUT_MS,
            max_output_bytes: 256 * 1024,
            max_model_bytes: 256 * 1024,            preview_direction: "head",        }
    }
    fn execute(&self, input: &Value, ctx: &ToolContext) -> Result<String, ToolError> {
        check_cancelled(ctx)?;
        // 批量模式：paths 与 file_path 互斥；单文件路径走原逻辑（形状不变）。
        if let Some(paths) = input.get("paths") {
            return read_batch(paths, ctx);
        }
        if let Some(range) = input.get("range") {
            return read_byte_range(range, input, ctx);
        }
        let raw = require_string(input, "file_path")?;
        let path = resolve_workspace_path(ctx, raw)?;
        let is_pdf = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false);
        let pages = optional_string(input, "pages");

        if is_pdf {
            let metadata = std::fs::metadata(&path).map_err(|error| {
                ToolError::new(
                    ToolErrorCode::ExecutionFailed,
                    format!("stat {raw}: {error}"),
                )
            })?;
            if let Some(pages_input) = pages {
                let cancelled = ctx.cancel.clone();
                let out = super::read_pdf::read_pdf_pages_json(
                    raw,
                    &path,
                    pages_input,
                    metadata.len(),
                    &cancelled,
                )?;
                if let Ok(mut read_state) = ctx.read_state.lock() {
                    read_state.insert(path);
                }
                return Ok(out);
            }
            if metadata.len() > READ_PDF_NATIVE_MAX_INPUT_BYTES {
                return Err(ToolError::new(
                    ToolErrorCode::InvalidInput,
                    format!(
                        "{raw} exceeds the {READ_PDF_NATIVE_MAX_INPUT_BYTES} byte native PDF limit"
                    ),
                ));
            }
            let bytes = std::fs::read(&path).map_err(|error| {
                ToolError::new(
                    ToolErrorCode::ExecutionFailed,
                    format!("read {raw}: {error}"),
                )
            })?;
            if bytes.len() < 5 || &bytes[..5] != b"%PDF-" {
                return Err(ToolError::new(
                    ToolErrorCode::InvalidInput,
                    format!("{raw} is not a valid PDF (missing %PDF- header)"),
                ));
            }
            // Native page-count gate (TS PDF_TOO_MANY_PAGES analogue): only
            // enforced when pdfinfo is installed and reports a count.
            {
                let cancelled = ctx.cancel.clone();
                super::read_pdf::check_native_page_limit(&path, &cancelled)?;
            }
            if let Ok(mut read_state) = ctx.read_state.lock() {
                read_state.insert(path);
            }
            let payload = json!({
                "type": "pdf",
                "filePath": raw,
                "base64": super::read_image::base64_encode(&bytes),
                "originalSize": bytes.len(),
            });
            return Ok(payload.to_string());
        }

        if pages.is_some() {
            return Err(ToolError::new(
                ToolErrorCode::InvalidInput,
                "Read.pages is only valid for PDF files".to_string(),
            ));
        }
        let metadata = std::fs::metadata(&path).map_err(|error| {
            ToolError::new(
                ToolErrorCode::ExecutionFailed,
                format!("stat {raw}: {error}"),
            )
        })?;
        if metadata.len() > READ_MAX_FILE_SIZE_BYTES {
            return Err(ToolError::new(
                ToolErrorCode::InvalidInput,
                format!("{raw} exceeds the {READ_MAX_FILE_SIZE_BYTES} byte read limit"),
            ));
        }
        // mtime+size 校验的读取缓存：同一会话反复 Read 同一文件时直接命中，
        // 不再重复磁盘读与解析（重复读是模型轮次里最大的时间浪费源之一）。
        let (content, _cache_hit) = read_cached(&path).map_err(|error| {
            ToolError::new(
                ToolErrorCode::ExecutionFailed,
                format!("read {raw}: {error}"),
            )
        })?;
        let offset = optional_u64(input, "offset")
            .map(|value| value as usize)
            .unwrap_or(1)
            .max(1);
        let limit = optional_u64(input, "limit")
            .map(|value| value as usize)
            .unwrap_or(DEFAULT_READ_LINES);
        let mut out = String::new();
        for (index, line) in content.lines().enumerate().skip(offset - 1).take(limit) {
            let shown: String = line.chars().take(DEFAULT_READ_LINE_CHARS).collect();
            out.push_str(&format!("{:>6}\t{}\n", index + 1, shown));
        }
        if let Ok(mut read_state) = ctx.read_state.lock() {
            read_state.insert(path);
        }
        Ok(out)
    }
}
/// 批量读：`Read.paths`（1–50 个 workspace 相对路径）。逐文件读，单文件失败
/// 记为 `{filePath, error}` 不中断整批——与 kernel `fs.readMany` 语义一致。
/// 这里直接复用单文件读取管线（含 PDF 分支），保证行格式与单读完全一致。
fn read_batch(paths: &Value, ctx: &ToolContext) -> Result<String, ToolError> {
    let Some(list) = paths.as_array() else {
        return Err(ToolError::new(
            ToolErrorCode::InvalidInput,
            "paths must be an array of strings".to_string(),
        ));
    };
    if list.is_empty() || list.len() > 50 {
        return Err(ToolError::new(
            ToolErrorCode::InvalidInput,
            format!("paths must contain 1-50 entries, got {}", list.len()),
        ));
    }
    let mut results = Vec::with_capacity(list.len());
    for entry in list {
        let Some(raw) = entry.as_str() else {
            return Err(ToolError::new(
                ToolErrorCode::InvalidInput,
                "paths must be an array of strings".to_string(),
            ));
        };
        let mut item = json!({ "filePath": raw });
        // 单文件失败不影响其余条目；输入错误（如路径逃逸）也按 per-file error 记。
        match ReadTool.execute(&json!({ "file_path": raw }), ctx) {
            Ok(content) => item["content"] = Value::String(content),
            Err(error) => item["error"] = Value::String(error.to_model_text()),
        }
        results.push(item);
    }
    Ok(json!({ "files": results }).to_string())
}

/// 字节区间读：`Read.range = {start, end}`（0 基、end 独占）。大文件/二进制切片；
/// 切片不是合法 UTF-8 时回 base64。与 offset/limit/pages 互斥（在入口处已分流，
/// 这里再挡一次防组合误用）。
fn read_byte_range(range: &Value, input: &Value, ctx: &ToolContext) -> Result<String, ToolError> {
    if input.get("offset").is_some() || input.get("limit").is_some() || input.get("pages").is_some()
    {
        return Err(ToolError::new(
            ToolErrorCode::InvalidInput,
            "range is mutually exclusive with offset/limit/pages".to_string(),
        ));
    }
    let start = range
        .get("start")
        .and_then(Value::as_u64)
        .ok_or_else(|| ToolError::new(ToolErrorCode::InvalidInput, "range.start is required"))?;
    let end = range
        .get("end")
        .and_then(Value::as_u64)
        .ok_or_else(|| ToolError::new(ToolErrorCode::InvalidInput, "range.end is required"))?;
    if end <= start {
        return Err(ToolError::new(
            ToolErrorCode::InvalidInput,
            "range.end must be greater than range.start".to_string(),
        ));
    }
    let raw = require_string(input, "file_path")?;
    let path = resolve_workspace_path(ctx, raw)?;
    let file = std::fs::File::open(&path).map_err(|error| {
        ToolError::new(
            ToolErrorCode::ExecutionFailed,
            format!("open {raw}: {error}"),
        )
    })?;
    let len = file
        .metadata()
        .map_err(|error| {
            ToolError::new(
                ToolErrorCode::ExecutionFailed,
                format!("stat {raw}: {error}"),
            )
        })?
        .len();
    if start >= len {
        return Err(ToolError::new(
            ToolErrorCode::InvalidInput,
            format!("range.start {start} is beyond file size {len}"),
        ));
    }
    use std::io::{Read as _, Seek as _, SeekFrom};
    let mut file = file;
    file.seek(SeekFrom::Start(start)).map_err(|error| {
        ToolError::new(
            ToolErrorCode::ExecutionFailed,
            format!("seek {raw}: {error}"),
        )
    })?;
    let cap = end.min(len) - start;
    let mut bytes = vec![0u8; cap as usize];
    let mut filled = 0usize;
    while filled < bytes.len() {
        let read = file.read(&mut bytes[filled..]).map_err(|error| {
            ToolError::new(
                ToolErrorCode::ExecutionFailed,
                format!("read {raw}: {error}"),
            )
        })?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    bytes.truncate(filled);
    match String::from_utf8(bytes.clone()) {
        Ok(text) => Ok(json!({ "filePath": raw, "start": start, "end": start + filled as u64, "encoding": "utf8", "text": text }).to_string()),
        Err(_) => Ok(json!({ "filePath": raw, "start": start, "end": start + filled as u64, "encoding": "base64", "base64": super::read_image::base64_encode(&bytes) }).to_string()),
    }
}

pub struct WriteTool;
impl Tool for WriteTool {
    fn contract(&self) -> ToolContract {
        ToolContract {
            name: "Write".to_string(),
            description: "Create or overwrite a file inside the workspace. Creates parent directories. Max 8 MiB.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "file_path": string_schema("path relative to the workspace root"),
                    "content": string_schema("full file content"),
                },
                "required": ["file_path", "content"],
            }),
            read_only: false,
            destructive: false,
            concurrent_safe: false,
            side_effect_scope: super::SCOPE_WORKSPACE,
            timeout_ms: 10_000,
            max_output_bytes: 4 * 1024,
            max_model_bytes: 4 * 1024,            preview_direction: "head",        }
    }
    fn execute(&self, input: &Value, ctx: &ToolContext) -> Result<String, ToolError> {
        check_cancelled(ctx)?;
        let raw = require_string(input, "file_path")?;
        let content = require_string(input, "content")?;
        if content.len() > MAX_WRITE_BYTES {
            return Err(ToolError::new(
                ToolErrorCode::InvalidInput,
                format!("content exceeds {MAX_WRITE_BYTES} byte cap"),
            ));
        }
        let path = resolve_workspace_path(ctx, raw)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                ToolError::new(
                    ToolErrorCode::ExecutionFailed,
                    format!("mkdir {raw}: {error}"),
                )
            })?;
        }
        std::fs::write(&path, content).map_err(|error| {
            ToolError::new(
                ToolErrorCode::ExecutionFailed,
                format!("write {raw}: {error}"),
            )
        })?;
        // 落盘后失效读缓存（Write 覆盖旧内容，缓存必须同步失效）。
        invalidate_read_cache(&path);
        Ok(format!("wrote {} bytes to {raw}", content.len()))
    }
}
pub struct EditTool;
impl Tool for EditTool {
    fn contract(&self) -> ToolContract {
        ToolContract {
            name: "Edit".to_string(),
            description: "Replace an exact string in a file. old_string must be unique unless replace_all is set. The file must be Read first.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "file_path": string_schema("path relative to the workspace root"),
                    "old_string": string_schema("exact text to replace"),
                    "new_string": string_schema("replacement text"),
                    "replace_all": {"type": "boolean", "description": "replace every occurrence"},
                    "dryRun": {"type": "boolean", "description": "Validate only: check every old_string exists with the expected occurrence count and report what would change, without writing. File contents are left untouched."},
                    "edits": {"type": "array", "minItems": 1, "maxItems": 50, "description": "Atomic multi-file edit. Each item: {file_path, old_string, new_string, replace_all?}. ALL edits are validated first (read-before-edit per file, every old_string found); only then are writes applied. If any edit fails validation nothing is written.", "items": {"type": "object", "properties": {"file_path": {"type": "string"}, "old_string": {"type": "string"}, "new_string": {"type": "string"}, "replace_all": {"type": "boolean"}}, "required": ["file_path", "old_string", "new_string"], "additionalProperties": false}},
                },
                "required": [],
            }),
            read_only: false,
            destructive: false,
            concurrent_safe: false,
            side_effect_scope: super::SCOPE_WORKSPACE,
            timeout_ms: 10_000,
            max_output_bytes: 4 * 1024,
            max_model_bytes: 4 * 1024,            preview_direction: "head",        }
    }
    fn execute(&self, input: &Value, ctx: &ToolContext) -> Result<String, ToolError> {
        check_cancelled(ctx)?;
        // 多文件原子编辑：先全部校验（read-before-edit + old_string 命中数），
        // 再统一写入——任一校验失败则一个字节都不动。
        if let Some(edits) = input.get("edits") {
            return edit_many(edits, input, ctx);
        }
        let raw = require_string(input, "file_path")?;
        let old_string = require_string(input, "old_string")?;
        let new_string = require_string(input, "new_string")?;
        let replace_all = input
            .get("replace_all")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let dry_run = input
            .get("dryRun")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let (updated, occurrences) = {
            let path = resolve_workspace_path(ctx, raw)?;
            let read_first = ctx
                .read_state
                .lock()
                .map(|state| state.contains(&path))
                .unwrap_or(false);
            if !read_first {
                return Err(ToolError::new(
                    ToolErrorCode::PermissionDenied,
                    format!("Read {raw} before editing it (read-before-edit is enforced)"),
                ));
            }
            // read-before-edit 的二次读取走同一缓存：刚 Read 过的文件这里是命中。
            let (content, _cache_hit) = read_cached(&path).map_err(|error| {
                ToolError::new(
                    ToolErrorCode::ExecutionFailed,
                    format!("read {raw}: {error}"),
                )
            })?;
            let occurrences = content.matches(old_string).count();
            if occurrences == 0 {
                return Err(ToolError::new(
                    ToolErrorCode::InvalidInput,
                    "old_string not found in file".to_string(),
                ));
            }
            if occurrences > 1 && !replace_all {
                return Err(ToolError::new(
                    ToolErrorCode::InvalidInput,
                    format!(
                        "old_string matches {occurrences} times; make it unique or set replace_all"
                    ),
                ));
            }
            let updated = if replace_all {
                content.replace(old_string, new_string)
            } else {
                content.replacen(old_string, new_string, 1)
            };
            (updated, occurrences)
        };
        if dry_run {
            return Ok(json!({
                "dryRun": true,
                "filePath": raw,
                "occurrences": occurrences,
                "wouldChange": updated,
            })
            .to_string());
        }
        let path = resolve_workspace_path(ctx, raw)?;
        std::fs::write(&path, &updated).map_err(|error| {
            ToolError::new(
                ToolErrorCode::ExecutionFailed,
                format!("write {raw}: {error}"),
            )
        })?;
        // 落盘后失效读缓存，防止同 mtime 粒度内的旧内容被复用。
        invalidate_read_cache(&path);
        Ok(format!(
            "edited {raw} ({occurrences} replacement{})",
            if occurrences == 1 { "" } else { "s" }
        ))
    }
}

/// 多文件原子编辑：两阶段。阶段一逐条校验（路径策略、read-before-edit、
/// old_string 命中数），把 (path, updated) 全部算好；阶段二统一落盘。
/// 任一校验失败 → 直接返回错误，磁盘一个字节都不动。
fn edit_many(edits: &Value, top: &Value, ctx: &ToolContext) -> Result<String, ToolError> {
    let Some(list) = edits.as_array() else {
        return Err(ToolError::new(
            ToolErrorCode::InvalidInput,
            "edits must be an array".to_string(),
        ));
    };
    if list.is_empty() || list.len() > 50 {
        return Err(ToolError::new(
            ToolErrorCode::InvalidInput,
            format!("edits must contain 1-50 entries, got {}", list.len()),
        ));
    }
    // 顶层 dryRun 传播到每一条（也接受单条内 dryRun，两条都真才算 dry）。
    let top_dry = top.get("dryRun").and_then(Value::as_bool).unwrap_or(false);
    let mut planned: Vec<(PathBuf, String, usize, bool)> = Vec::with_capacity(list.len());
    for (index, entry) in list.iter().enumerate() {
        let fail = |code: ToolErrorCode, message: String| {
            ToolError::new(code, format!("edits[{index}]: {message}"))
        };
        let raw = entry
            .get("file_path")
            .and_then(Value::as_str)
            .ok_or_else(|| fail(ToolErrorCode::InvalidInput, "file_path is required".into()))?;
        let old_string = entry
            .get("old_string")
            .and_then(Value::as_str)
            .ok_or_else(|| fail(ToolErrorCode::InvalidInput, "old_string is required".into()))?;
        let new_string = entry
            .get("new_string")
            .and_then(Value::as_str)
            .ok_or_else(|| fail(ToolErrorCode::InvalidInput, "new_string is required".into()))?;
        let replace_all = entry
            .get("replace_all")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let path =
            resolve_workspace_path(ctx, raw).map_err(|error| fail(error.code, error.message))?;
        let read_first = ctx
            .read_state
            .lock()
            .map(|state| state.contains(&path))
            .unwrap_or(false);
        if !read_first {
            return Err(fail(
                ToolErrorCode::PermissionDenied,
                format!("Read {raw} before editing it (read-before-edit is enforced)"),
            ));
        }
        let (content, _cache_hit) = read_cached(&path).map_err(|error| {
            fail(
                ToolErrorCode::ExecutionFailed,
                format!("read {raw}: {error}"),
            )
        })?;
        let occurrences = content.matches(old_string).count();
        if occurrences == 0 {
            return Err(fail(
                ToolErrorCode::InvalidInput,
                "old_string not found in file".to_string(),
            ));
        }
        if occurrences > 1 && !replace_all {
            return Err(fail(
                ToolErrorCode::InvalidInput,
                format!(
                    "old_string matches {occurrences} times; make it unique or set replace_all"
                ),
            ));
        }
        let updated = if replace_all {
            content.replace(old_string, new_string)
        } else {
            content.replacen(old_string, new_string, 1)
        };
        planned.push((path, updated, occurrences, top_dry));
    }
    if top_dry {
        // dryRun：只报告，不写。
        let report: Vec<Value> = planned
            .iter()
            .map(|(path, updated, occurrences, _)| {
                json!({
                    "filePath": path.strip_prefix(&ctx.workspace_root).unwrap_or(path).to_string_lossy(),
                    "occurrences": occurrences,
                    "wouldChange": updated,
                })
            })
            .collect();
        return Ok(json!({ "dryRun": true, "edits": report }).to_string());
    }
    for (path, updated, _, _) in &planned {
        std::fs::write(path, updated).map_err(|error| {
            ToolError::new(
                ToolErrorCode::ExecutionFailed,
                format!("write {}: {error}", path.display()),
            )
        })?;
        invalidate_read_cache(path);
    }
    Ok(format!(
        "edited {} file{} ({})",
        planned.len(),
        if planned.len() == 1 { "" } else { "s" },
        planned
            .iter()
            .map(|(path, _, occurrences, _)| format!(
                "{}: {} replacement{}",
                path.strip_prefix(&ctx.workspace_root)
                    .unwrap_or(path)
                    .to_string_lossy(),
                occurrences,
                if *occurrences == 1 { "" } else { "s" }
            ))
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    fn test_ctx(root: &Path, full_access: bool) -> ToolContext {
        ToolContext {
            workspace_root: root.to_path_buf(),
            full_access,
            interactive: false,
            trace_id: "t".to_string(),
            turn_id: "turn".to_string(),
            read_state: Arc::new(Mutex::new(std::collections::HashSet::new())),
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
            offpeak: None,
            zvec: None,
            kernel: None,
        }
    }
    fn temp_workspace(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("zcode-host-tools-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("workspace");
        dir
    }
    #[test]
    fn path_policy_rejects_escape_and_absolute() {
        let root = temp_workspace("paths");
        let ctx = test_ctx(&root, false);
        assert!(resolve_workspace_path(&ctx, "../outside.txt").is_err());
        assert!(resolve_workspace_path(&ctx, "/etc/passwd").is_err());
        assert!(resolve_workspace_path(&ctx, "a/b/c.txt").is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn read_cache_hits_until_content_or_write_invalidates() {
        let root = temp_workspace("cache");
        let path = root.join("cache.txt");
        std::fs::write(&path, "v1").expect("seed");
        let (first, hit) = read_cached(&path).expect("first read");
        assert!(!hit, "first read is a miss");
        assert_eq!(first, "v1");
        let (second, hit) = read_cached(&path).expect("second read");
        assert!(hit, "unchanged file must hit the cache");
        assert_eq!(second, "v1");
        // 外部修改（体积变化一定使 size 校验失效）→ 必须重读，不能返回旧内容。
        std::fs::write(&path, "v2-longer").expect("external modify");
        let (third, hit) = read_cached(&path).expect("third read");
        assert!(!hit, "changed file must be re-read");
        assert_eq!(third, "v2-longer");
        // 工具写路径的主动失效确实移除缓存项。
        invalidate_read_cache(&path);
        assert!(!read_cache().lock().expect("cache").contains_key(&path));
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn read_batch_reports_per_file_results() {
        let root = temp_workspace("batch");
        let ctx = test_ctx(&root, true);
        WriteTool
            .execute(&json!({"file_path": "a.txt", "content": "alpha"}), &ctx)
            .expect("write a");
        WriteTool
            .execute(&json!({"file_path": "b.txt", "content": "beta"}), &ctx)
            .expect("write b");
        let out = ReadTool
            .execute(&json!({"paths": ["a.txt", "missing.txt", "b.txt"]}), &ctx)
            .expect("batch read");
        let parsed: Value = serde_json::from_str(&out).expect("json");
        let files = parsed["files"].as_array().expect("files array");
        assert_eq!(files.len(), 3);
        assert!(files[0]["content"].as_str().unwrap_or("").contains("alpha"));
        assert!(
            files[1].get("error").is_some(),
            "missing file is an error entry, not a batch abort"
        );
        assert!(files[2]["content"].as_str().unwrap_or("").contains("beta"));
        // 空数组 / 超量 → 输入错误
        assert!(ReadTool.execute(&json!({"paths": []}), &ctx).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn read_byte_range_utf8_and_binary() {
        let root = temp_workspace("range");
        let ctx = test_ctx(&root, true);
        WriteTool
            .execute(
                &json!({"file_path": "t.txt", "content": "0123456789"}),
                &ctx,
            )
            .expect("write");
        let out = ReadTool
            .execute(
                &json!({"file_path": "t.txt", "range": {"start": 2, "end": 5}}),
                &ctx,
            )
            .expect("range read");
        let parsed: Value = serde_json::from_str(&out).expect("json");
        assert_eq!(parsed["encoding"], "utf8");
        assert_eq!(parsed["text"], "234");
        // end <= start 拒绝；start 越界拒绝
        assert!(ReadTool
            .execute(
                &json!({"file_path": "t.txt", "range": {"start": 5, "end": 5}}),
                &ctx
            )
            .is_err());
        assert!(ReadTool
            .execute(
                &json!({"file_path": "t.txt", "range": {"start": 99, "end": 100}}),
                &ctx
            )
            .is_err());
        // 二进制切片 → base64
        let binary: Vec<u8> = (200u8..=250).collect();
        std::fs::write(root.join("bin.dat"), &binary).expect("binary write");
        let out = ReadTool
            .execute(
                &json!({"file_path": "bin.dat", "range": {"start": 0, "end": 4}}),
                &ctx,
            )
            .expect("binary range");
        let parsed: Value = serde_json::from_str(&out).expect("json");
        assert_eq!(parsed["encoding"], "base64");
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn edit_dry_run_does_not_write() {
        let root = temp_workspace("dryrun");
        let ctx = test_ctx(&root, true);
        WriteTool
            .execute(&json!({"file_path": "d.txt", "content": "keep me"}), &ctx)
            .expect("write");
        ReadTool
            .execute(&json!({"file_path": "d.txt"}), &ctx)
            .expect("read");
        let out = EditTool
            .execute(
                &json!({"file_path": "d.txt", "old_string": "keep", "new_string": "drop", "dryRun": true}),
                &ctx,
            )
            .expect("dry run");
        let parsed: Value = serde_json::from_str(&out).expect("json");
        assert_eq!(parsed["dryRun"], true);
        assert_eq!(parsed["occurrences"], 1);
        assert_eq!(
            std::fs::read_to_string(root.join("d.txt")).expect("read back"),
            "keep me",
            "dry run must not write"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn edit_many_is_atomic_on_validation_failure() {
        let root = temp_workspace("many");
        let ctx = test_ctx(&root, true);
        WriteTool
            .execute(&json!({"file_path": "f1.txt", "content": "one"}), &ctx)
            .expect("write f1");
        WriteTool
            .execute(&json!({"file_path": "f2.txt", "content": "two"}), &ctx)
            .expect("write f2");
        ReadTool
            .execute(&json!({"file_path": "f1.txt"}), &ctx)
            .expect("read f1");
        ReadTool
            .execute(&json!({"file_path": "f2.txt"}), &ctx)
            .expect("read f2");
        // f2 的 old_string 不存在 → 整批失败，f1 也不许被改。
        let failed = EditTool.execute(
            &json!({"edits": [
                {"file_path": "f1.txt", "old_string": "one", "new_string": "1"},
                {"file_path": "f2.txt", "old_string": "nope", "new_string": "2"}
            ]}),
            &ctx,
        );
        assert!(failed.is_err(), "atomicity: one bad edit fails the batch");
        assert_eq!(
            std::fs::read_to_string(root.join("f1.txt")).expect("f1 unchanged"),
            "one"
        );
        // 全部有效 → 两个文件都改。
        EditTool
            .execute(
                &json!({"edits": [
                    {"file_path": "f1.txt", "old_string": "one", "new_string": "1"},
                    {"file_path": "f2.txt", "old_string": "two", "new_string": "2"}
                ]}),
                &ctx,
            )
            .expect("multi edit");
        assert_eq!(
            std::fs::read_to_string(root.join("f1.txt")).expect("f1"),
            "1"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("f2.txt")).expect("f2"),
            "2"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn write_then_read_then_edit_round_trip() {
        let root = temp_workspace("roundtrip");
        let ctx = test_ctx(&root, true);
        let write = WriteTool;
        let read = ReadTool;
        let edit = EditTool;
        write
            .execute(
                &json!({"file_path": "notes/a.txt", "content": "hello\nworld\n"}),
                &ctx,
            )
            .expect("write");
        let output = read
            .execute(&json!({"file_path": "notes/a.txt"}), &ctx)
            .expect("read");
        assert!(output.contains("hello"));
        // edit 前未读 → 拒绝（换一个文件验证 read-before-edit）
        let denied = edit.execute(
            &json!({"file_path": "notes/a.txt", "old_string": "hello", "new_string": "hi"}),
            &test_ctx(&root, true),
        );
        assert!(denied.is_err(), "read-before-edit must gate Edit");
        edit.execute(
            &json!({"file_path": "notes/a.txt", "old_string": "world", "new_string": "rust"}),
            &ctx,
        )
        .expect("edit after read");
        let after = std::fs::read_to_string(root.join("notes/a.txt")).expect("read back");
        assert_eq!(after, "hello\nrust\n");
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn edit_requires_unique_match() {
        let root = temp_workspace("unique");
        let ctx = test_ctx(&root, true);
        WriteTool
            .execute(&json!({"file_path": "dup.txt", "content": "x\nx\n"}), &ctx)
            .expect("write");
        ReadTool
            .execute(&json!({"file_path": "dup.txt"}), &ctx)
            .expect("read");
        let ambiguous = EditTool.execute(
            &json!({"file_path": "dup.txt", "old_string": "x", "new_string": "y"}),
            &ctx,
        );
        assert!(ambiguous.is_err());
        EditTool
            .execute(
                &json!({"file_path": "dup.txt", "old_string": "x", "new_string": "y", "replace_all": true}),
                &ctx,
            )
            .expect("replace_all");
        assert_eq!(
            std::fs::read_to_string(root.join("dup.txt")).expect("read"),
            "y\ny\n"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn cancelled_context_blocks_execution() {
        let root = temp_workspace("cancel");
        let ctx = test_ctx(&root, true);
        ctx.cancel.store(true, Ordering::SeqCst);
        let result = WriteTool.execute(&json!({"file_path": "nope.txt", "content": "x"}), &ctx);
        assert!(matches!(
            result,
            Err(error) if matches!(error.code, ToolErrorCode::Cancelled)
        ));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn read_native_pdf_returns_base64_and_pages_attempt_render() {
        let root = temp_workspace("pdf");
        let ctx = test_ctx(&root, true);
        let pdf_bytes = b"%PDF-1.4\n%fake\n1 0 obj\n<<>>\nendobj\ntrailer\n<<>>\n%%EOF\n";
        std::fs::write(root.join("doc.pdf"), pdf_bytes).expect("write pdf");
        let out = ReadTool
            .execute(&json!({"file_path": "doc.pdf"}), &ctx)
            .expect("read pdf");
        let parsed: serde_json::Value = serde_json::from_str(&out).expect("json payload");
        assert_eq!(parsed["type"], "pdf");
        assert_eq!(parsed["originalSize"], pdf_bytes.len());
        assert!(!parsed["base64"].as_str().unwrap_or("").is_empty());
        // `pages` now attempts a real poppler render: a fake PDF fails as
        // corrupted / process_failed when poppler is present, or as the
        // poppler-missing configuration error when it is absent — never as the
        // removed generic "not available in this Rust host" rejection.
        let pages = ReadTool.execute(&json!({"file_path": "doc.pdf", "pages": "1-2"}), &ctx);
        let err = pages.expect_err("fake pdf must fail to render");
        assert!(
            !err.message.contains("not available in this Rust host"),
            "old rejection must be gone: {}",
            err.message
        );
        assert!(
            err.message.contains("pdftoppm")
                || err.message.contains("poppler")
                || err.message.contains("corrupted")
                || err.message.contains("pdftoppm failed"),
            "unexpected pages error: {}",
            err.message
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn read_rejects_pages_on_non_pdf() {
        let root = temp_workspace("pdf-pages");
        let ctx = test_ctx(&root, true);
        std::fs::write(root.join("a.txt"), "hi").expect("write");
        let err = ReadTool.execute(&json!({"file_path": "a.txt", "pages": "1"}), &ctx);
        assert!(err.is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
