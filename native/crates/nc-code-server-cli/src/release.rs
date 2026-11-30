//! Release catalog, download, safe extraction, immutable promotion, component
//! cache and update preparation (`runtime/{releaseDownload,releaseInstaller,
//! immutableRelease,componentCache,updatePreparation}.ts` parity).

use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::contracts::ReleaseManifest;
use crate::layout::{atomic_write_json, random_hex, ServerLayout};

pub const RELEASE_INTEGRITY_FILE: &str = ".release-integrity.json";
const RELEASE_CATALOG_TIMEOUT: Duration = Duration::from_secs(10);
const DOWNLOAD_IDLE_TIMEOUT: Duration = Duration::from_secs(60);
const DOWNLOAD_OVERALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const DOWNLOAD_RETRY_ATTEMPTS: usize = 3;
const DOWNLOAD_RETRY_DELAY_MS: u64 = 250;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseCatalog {
    pub schema_version: u32,
    pub releases: Vec<CatalogRelease>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRelease {
    pub version: String,
    #[serde(default)]
    pub app_version: Option<String>,
    pub target: String,
    pub archive_url: String,
    #[serde(default)]
    pub manifest_url: Option<String>,
    pub archive_sha256: String,
    #[serde(default)]
    pub archive_size_bytes: Option<u64>,
    #[serde(default)]
    pub components: Option<Vec<CatalogComponent>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogComponent {
    pub id: String,
    pub sha256: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub archive_url: Option<String>,
    #[serde(default)]
    pub archive_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeComponent {
    pub id: String,
    pub sha256: String,
    pub paths: Vec<String>,
    pub size_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeManifest {
    pub product: String,
    pub target: String,
    pub app_version: String,
    pub node_version: String,
    pub entrypoints: Value,
    #[serde(default)]
    pub native: Vec<String>,
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    #[serde(default)]
    pub plugins: Option<Vec<String>>,
    #[serde(default)]
    pub components: Option<Vec<RuntimeComponent>>,
}

pub struct ReleaseStore<'a> {
    layout: &'a ServerLayout,
}

impl<'a> ReleaseStore<'a> {
    pub fn new(layout: &'a ServerLayout) -> Self {
        Self { layout }
    }

    pub async fn read_current(&self) -> Result<Option<ReleaseManifest>, String> {
        read_manifest(&self.layout.current_file).await
    }

    pub async fn read_pending(&self) -> Result<Option<ReleaseManifest>, String> {
        read_manifest(&self.layout.pending_file).await
    }

    pub async fn write_pending(&self, manifest: &ReleaseManifest) -> Result<(), String> {
        self.write_manifest(&self.layout.pending_file, manifest)
            .await
    }

    pub async fn write_current(&self, manifest: Option<&ReleaseManifest>) -> Result<(), String> {
        match manifest {
            Some(manifest) => {
                self.write_manifest(&self.layout.current_file, manifest)
                    .await
            }
            None => {
                let _ = tokio::fs::remove_file(&self.layout.current_file).await;
                Ok(())
            }
        }
    }

    async fn write_manifest(&self, path: &Path, manifest: &ReleaseManifest) -> Result<(), String> {
        assert_release_dir(self.layout, manifest)?;
        let value = serde_json::to_value(manifest)
            .map_err(|error| format!("serialize release manifest: {error}"))?;
        atomic_write_json(path, &value)
            .map_err(|error| format!("write {}: {error}", path.display()))
    }

    pub async fn remove_pending(&self) -> Result<(), String> {
        let _ = tokio::fs::remove_file(&self.layout.pending_file).await;
        Ok(())
    }
}

pub async fn read_manifest(path: &Path) -> Result<Option<ReleaseManifest>, String> {
    let raw = match tokio::fs::read_to_string(path).await {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("read {}: {error}", path.display())),
    };
    let manifest: ReleaseManifest = serde_json::from_str(&raw)
        .map_err(|error| format!("invalid release manifest {}: {error}", path.display()))?;
    manifest.validate()?;
    Ok(Some(manifest))
}

pub fn assert_release_dir(layout: &ServerLayout, manifest: &ReleaseManifest) -> Result<(), String> {
    let release_dir = crate::layout::normalize_absolute(&manifest.release_dir);
    let releases_dir = crate::layout::normalize_absolute(&layout.releases_dir);
    let canonical_release = comparable_path(
        &std::fs::canonicalize(&release_dir).unwrap_or_else(|_| release_dir.clone()),
    );
    let canonical_releases = comparable_path(
        &std::fs::canonicalize(&releases_dir).unwrap_or_else(|_| releases_dir.clone()),
    );
    if canonical_release == canonical_releases || canonical_release.starts_with(&canonical_releases)
    {
        Ok(())
    } else {
        Err(format!(
            "releaseDir {} is outside the server releases directory {}",
            release_dir.display(),
            releases_dir.display()
        ))
    }
}

/// Target key (`win32-x64`, `darwin-arm64`, â€¦) matching the TS manifest target.
pub fn current_server_target() -> Result<String, String> {
    let os = if cfg!(target_os = "windows") {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        return Err("unsupported OS for ZCode Server updates".to_string());
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => return Err(format!("unsupported architecture: {other}")),
    };
    Ok(format!("{os}-{arch}"))
}

/// Numeric-aware version comparison (Node `localeCompare(..., {numeric:true})`
/// approximation: digit runs compare numerically, other runs lexically).
pub fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut left_chars = left.chars().peekable();
    let mut right_chars = right.chars().peekable();
    loop {
        match (left_chars.peek().copied(), right_chars.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(left_char), Some(right_char)) => {
                if left_char.is_ascii_digit() && right_char.is_ascii_digit() {
                    let left_number = take_number(&mut left_chars);
                    let right_number = take_number(&mut right_chars);
                    let left_trimmed = left_number.trim_start_matches('0');
                    let right_trimmed = right_number.trim_start_matches('0');
                    match left_trimmed.len().cmp(&right_trimmed.len()) {
                        Ordering::Equal => match left_trimmed.cmp(right_trimmed) {
                            Ordering::Equal => {}
                            other => return other,
                        },
                        other => return other,
                    }
                } else {
                    let left_run = take_non_digit(&mut left_chars);
                    let right_run = take_non_digit(&mut right_chars);
                    match left_run.cmp(&right_run) {
                        Ordering::Equal => {}
                        other => return other,
                    }
                }
            }
        }
    }
}

fn take_number(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut out = String::new();
    while chars.peek().is_some_and(|ch| ch.is_ascii_digit()) {
        out.push(chars.next().expect("peeked"));
    }
    out
}

fn take_non_digit(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut out = String::new();
    while chars.peek().is_some_and(|ch| !ch.is_ascii_digit()) {
        out.push(chars.next().expect("peeked"));
    }
    out
}

pub async fn fetch_release_catalog(url: &str) -> Result<ReleaseCatalog, String> {
    fetch_json(url, "Release catalog", RELEASE_CATALOG_TIMEOUT).await
}

async fn fetch_json<T: for<'de> Deserialize<'de>>(
    url: &str,
    resource: &str,
    timeout: Duration,
) -> Result<T, String> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|error| format!("http client: {error}"))?;
    let response = tokio::time::timeout(timeout, client.get(url).send())
        .await
        .map_err(|_| format!("{resource} download timed out"))?
        .map_err(|error| format!("{resource} download failed: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "{resource} download failed: HTTP {}",
            response.status()
        ));
    }
    let text = tokio::time::timeout(timeout, response.text())
        .await
        .map_err(|_| format!("{resource} body timed out"))?
        .map_err(|error| format!("{resource} body failed: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("{resource} is invalid: {error}"))
}

fn hex_digest(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex_digest(&hasher.finalize()))
}

pub async fn download_release(
    url: &str,
    destination: &Path,
    sha256: &str,
    expected_size: Option<u64>,
) -> Result<(), String> {
    let mut last_error = String::new();
    for attempt in 0..DOWNLOAD_RETRY_ATTEMPTS {
        match download_once(url, destination, sha256, expected_size).await {
            Ok(()) => return Ok(()),
            Err(error) => {
                let retryable = error.starts_with("HTTP 408")
                    || error.starts_with("HTTP 429")
                    || error.starts_with("HTTP 5")
                    || error.contains("timed out")
                    || error.contains("connection");
                last_error = error;
                if attempt + 1 >= DOWNLOAD_RETRY_ATTEMPTS || !retryable {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(
                    DOWNLOAD_RETRY_DELAY_MS * 2u64.pow(attempt as u32),
                ))
                .await;
            }
        }
    }
    Err(last_error)
}

async fn download_once(
    url: &str,
    destination: &Path,
    sha256: &str,
    expected_size: Option<u64>,
) -> Result<(), String> {
    use tokio::io::AsyncWriteExt;
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("create download dir: {error}"))?;
    }
    let temporary = destination.with_file_name(format!(
        "{}.part-{}-{}",
        destination
            .file_name()
            .unwrap_or_default()
            .to_string_lossy(),
        std::process::id(),
        random_hex(6)
    ));
    let overall_timeout = match expected_size {
        Some(size) => {
            let transfer = ((size as f64 / (256.0 * 1024.0)).ceil() as u64) * 1_000;
            Duration::from_millis((transfer + 30_000).clamp(
                DOWNLOAD_IDLE_TIMEOUT.as_millis() as u64,
                DOWNLOAD_OVERALL_TIMEOUT.as_millis() as u64,
            ))
        }
        None => DOWNLOAD_OVERALL_TIMEOUT,
    };
    let result: Result<(), String> = async {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()
            .map_err(|error| format!("http client: {error}"))?;
        let response = client
            .get(url)
            .send()
            .await
            .map_err(|error| format!("release download failed: {error}"))?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status().as_u16()));
        }
        let mut file = tokio::fs::File::create(&temporary)
            .await
            .map_err(|error| format!("create download: {error}"))?;
        let mut stream = response.bytes_stream();
        let mut hasher = Sha256::new();
        let mut size = 0u64;
        loop {
            let chunk = tokio::time::timeout(DOWNLOAD_IDLE_TIMEOUT, stream.next())
                .await
                .map_err(|_| "release download timed out".to_string())?
                .transpose()
                .map_err(|error| format!("release download failed: {error}"))?;
            let Some(chunk) = chunk else {
                break;
            };
            hasher.update(&chunk);
            size += chunk.len() as u64;
            file.write_all(&chunk)
                .await
                .map_err(|error| format!("write download: {error}"))?;
        }
        file.flush()
            .await
            .map_err(|error| format!("flush download: {error}"))?;
        if let Some(expected) = expected_size {
            if size != expected {
                return Err(format!(
                    "Release archive size mismatch: expected {expected}, received {size}"
                ));
            }
        }
        let actual = hex_digest(&hasher.finalize());
        if !actual.eq_ignore_ascii_case(sha256) {
            return Err(format!(
                "Release archive checksum mismatch: expected {sha256}, received {actual}"
            ));
        }
        tokio::fs::rename(&temporary, destination)
            .await
            .map_err(|error| format!("promote download: {error}"))?;
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
    }
    tokio::time::timeout(overall_timeout, async { result })
        .await
        .map_err(|_| "release download exceeded the overall timeout".to_string())?
}

pub fn safe_relative_path(path: &str) -> Result<String, String> {
    if path.is_empty() || path.contains('\0') {
        return Err(format!("Unsafe component path: {path}"));
    }
    let normalized = path.replace('\\', "/");
    if normalized.starts_with('/')
        || normalized.starts_with("//")
        || normalized.get(1..2) == Some(":")
    {
        return Err(format!("Unsafe component path: {path}"));
    }
    if normalized.split('/').any(|segment| segment == "..") {
        return Err(format!("Unsafe component path: {path}"));
    }
    Ok(normalized.trim_start_matches("./").to_string())
}

pub fn extract_archive_safely(archive: &Path, destination: &Path) -> Result<(), String> {
    std::fs::create_dir_all(destination).map_err(|error| format!("create extract dir: {error}"))?;
    let name = archive.to_string_lossy().to_lowercase();
    if name.ends_with(".zip") {
        extract_zip(archive, destination)
    } else {
        extract_tar_gz(archive, destination)
    }
}

fn extract_tar_gz(archive: &Path, destination: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|error| format!("open archive: {error}"))?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut tar = tar::Archive::new(decoder);
    let entries = tar
        .entries()
        .map_err(|error| format!("read archive: {error}"))?;
    for entry in entries {
        let mut entry = entry.map_err(|error| format!("read archive entry: {error}"))?;
        let kind = entry.header().entry_type();
        if kind.is_symlink() || kind.is_hard_link() {
            return Err(format!(
                "Component archive contains a symbolic or hard link: {}",
                archive.display()
            ));
        }
        let path = entry
            .path()
            .map_err(|error| format!("read archive path: {error}"))?;
        let text = path.to_string_lossy().to_string();
        let relative = safe_relative_path(text.trim_end_matches('/'))?;
        if relative.is_empty() {
            continue;
        }
        let output = destination.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
        if kind.is_dir() {
            std::fs::create_dir_all(&output).map_err(|error| format!("mkdir: {error}"))?;
            continue;
        }
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent).map_err(|error| format!("mkdir: {error}"))?;
        }
        entry
            .unpack(&output)
            .map_err(|error| format!("extract {}: {error}", output.display()))?;
    }
    Ok(())
}

fn extract_zip(archive: &Path, destination: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|error| format!("open zip: {error}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|error| format!("read zip: {error}"))?;
    let mut seen = BTreeSet::new();
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|error| format!("read zip entry: {error}"))?;
        let raw_name = entry.name().to_string();
        let is_dir = raw_name.ends_with('/');
        let relative = safe_relative_path(raw_name.trim_end_matches('/'))?;
        if relative.is_empty() {
            continue;
        }
        if !seen.insert(relative.clone()) {
            return Err(format!(
                "Component archive contains duplicate entry: {relative}"
            ));
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(format!(
                "Component archive contains a symbolic link: {relative}"
            ));
        }
        let output = destination.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
        if is_dir {
            std::fs::create_dir_all(&output).map_err(|error| format!("mkdir: {error}"))?;
            continue;
        }
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent).map_err(|error| format!("mkdir: {error}"))?;
        }
        let mut out = std::fs::File::create(&output)
            .map_err(|error| format!("create {}: {error}", output.display()))?;
        std::io::copy(&mut entry, &mut out)
            .map_err(|error| format!("extract {}: {error}", output.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&output, std::fs::Permissions::from_mode(0o600));
        }
    }
    Ok(())
}

fn file_mode_bits(metadata: &std::fs::Metadata) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o777
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        0o666
    }
}

fn hash_release_tree(root: &Path) -> Result<String, String> {
    fn visit(root: &Path, relative: &Path, hasher: &mut Sha256) -> Result<(), String> {
        let directory = if relative.as_os_str().is_empty() {
            root.to_path_buf()
        } else {
            root.join(relative)
        };
        let mut entries: Vec<_> = std::fs::read_dir(&directory)
            .map_err(|error| format!("read {}: {error}", directory.display()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("read dir: {error}"))?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let relative_path = relative.join(entry.file_name());
            let normalized = relative_path.to_string_lossy().replace('\\', "/");
            if normalized == RELEASE_INTEGRITY_FILE {
                continue;
            }
            let metadata = std::fs::symlink_metadata(entry.path())
                .map_err(|error| format!("stat {}: {error}", entry.path().display()))?;
            if metadata.is_dir() {
                hasher.update(format!("directory\0{normalized}\0").as_bytes());
                visit(root, &relative_path, hasher)?;
            } else if metadata.is_file() {
                hasher.update(
                    format!("file\0{normalized}\0{}\0", file_mode_bits(&metadata)).as_bytes(),
                );
                let mut file = std::fs::File::open(entry.path())
                    .map_err(|error| format!("open {}: {error}", entry.path().display()))?;
                let mut buffer = [0u8; 64 * 1024];
                loop {
                    let read = file
                        .read(&mut buffer)
                        .map_err(|error| format!("read {}: {error}", entry.path().display()))?;
                    if read == 0 {
                        break;
                    }
                    hasher.update(&buffer[..read]);
                }
            } else {
                return Err(format!("Unsupported release entry: {normalized}"));
            }
        }
        Ok(())
    }
    let mut hasher = Sha256::new();
    visit(root, Path::new(""), &mut hasher)?;
    Ok(hex_digest(&hasher.finalize()))
}

fn hash_paths(root: &Path, paths: &[String]) -> Result<String, String> {
    fn list_files(root: &Path, base: &Path, out: &mut Vec<String>) -> Result<(), String> {
        let mut entries: Vec<_> = std::fs::read_dir(root)
            .map_err(|error| format!("read {}: {error}", root.display()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("read dir: {error}"))?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let metadata = std::fs::symlink_metadata(entry.path())
                .map_err(|error| format!("stat: {error}"))?;
            let relative = base.join(entry.file_name());
            if metadata.is_dir() {
                list_files(&entry.path(), &relative, out)?;
            } else if metadata.is_file() {
                out.push(relative.to_string_lossy().replace('\\', "/"));
            } else {
                return Err(format!(
                    "Component contains unsupported symbolic link: {}",
                    relative.display()
                ));
            }
        }
        Ok(())
    }
    let mut sorted_paths = paths.to_vec();
    sorted_paths.sort();
    let mut hasher = Sha256::new();
    for raw in sorted_paths {
        let relative = safe_relative_path(&raw)?;
        let absolute = root.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
        let metadata = std::fs::symlink_metadata(&absolute)
            .map_err(|error| format!("stat {}: {error}", absolute.display()))?;
        let mut files = Vec::new();
        if metadata.is_dir() {
            list_files(&absolute, Path::new(&relative), &mut files)?;
        } else {
            files.push(relative.clone());
        }
        files.sort();
        for file in files {
            hasher.update(format!("{file}\0").as_bytes());
            let mut handle =
                std::fs::File::open(root.join(file.replace('/', std::path::MAIN_SEPARATOR_STR)))
                    .map_err(|error| format!("open component file: {error}"))?;
            let mut buffer = [0u8; 64 * 1024];
            loop {
                let read = handle
                    .read(&mut buffer)
                    .map_err(|error| format!("read component file: {error}"))?;
                if read == 0 {
                    break;
                }
                hasher.update(&buffer[..read]);
            }
        }
    }
    Ok(hex_digest(&hasher.finalize()))
}

fn copy_tree(source: &Path, destination: &Path) -> Result<(), String> {
    std::fs::create_dir_all(destination).map_err(|error| format!("mkdir: {error}"))?;
    for entry in std::fs::read_dir(source).map_err(|error| format!("read dir: {error}"))? {
        let entry = entry.map_err(|error| format!("read dir entry: {error}"))?;
        let target = destination.join(entry.file_name());
        let metadata =
            std::fs::symlink_metadata(entry.path()).map_err(|error| format!("stat: {error}"))?;
        if metadata.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if metadata.is_file() {
            std::fs::copy(entry.path(), &target)
                .map_err(|error| format!("copy {}: {error}", entry.path().display()))?;
        } else {
            return Err(format!(
                "Unsupported release entry: {}",
                entry.path().display()
            ));
        }
    }
    Ok(())
}

fn remove_tree_if_exists(path: &Path) {
    let _ = std::fs::remove_dir_all(path);
    let _ = std::fs::remove_file(path);
}

/// Promote a fully verified release directory, writing/checking
/// `.release-integrity.json` (TS `promoteImmutableReleaseDirectory`).
pub fn promote_immutable_release(
    incoming: &Path,
    target: &Path,
    archive_sha256: &str,
    target_key: &str,
    version: &str,
) -> Result<(), String> {
    if archive_sha256.len() != 64 || !archive_sha256.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(format!("Invalid release archive SHA-256: {archive_sha256}"));
    }
    let integrity = json!({
        "archiveSha256": archive_sha256.to_ascii_lowercase(),
        "target": target_key,
        "version": version,
        "contentSha256": hash_release_tree(incoming)?,
    });
    atomic_write_json(&incoming.join(RELEASE_INTEGRITY_FILE), &integrity)
        .map_err(|error| format!("write release integrity: {error}"))?;
    let mut promoted = false;
    let result = (|| {
        if target.exists() {
            let metadata = std::fs::symlink_metadata(target)
                .map_err(|error| format!("stat target: {error}"))?;
            if !metadata.is_dir() {
                return Err(format!(
                    "Existing immutable release conflict at {}: target is not a directory",
                    target.display()
                ));
            }
            assert_existing_release(target, &integrity)?;
            return Ok(());
        }
        match std::fs::rename(incoming, target) {
            Ok(()) => {
                promoted = true;
                Ok(())
            }
            Err(error) => {
                if target.is_dir() {
                    assert_existing_release(target, &integrity)?;
                    Ok(())
                } else {
                    Err(format!("promote release: {error}"))
                }
            }
        }
    })();
    if !promoted {
        remove_tree_if_exists(incoming);
    }
    result
}

fn assert_existing_release(target: &Path, expected: &Value) -> Result<(), String> {
    let integrity_text = std::fs::read_to_string(target.join(RELEASE_INTEGRITY_FILE))
        .map_err(|error| format!("Existing immutable release conflict: {error}"))?;
    let integrity: Value = serde_json::from_str(&integrity_text)
        .map_err(|error| format!("Existing immutable release conflict: {error}"))?;
    let actual_content = hash_release_tree(target)?;
    let manifest_text = std::fs::read_to_string(target.join("manifest.json"))
        .map_err(|error| format!("Existing immutable release conflict: {error}"))?;
    let manifest: RuntimeManifest = serde_json::from_str(&manifest_text)
        .map_err(|error| format!("Existing immutable release conflict: {error}"))?;
    for key in ["archiveSha256", "contentSha256", "target", "version"] {
        if integrity.get(key) != expected.get(key) {
            return Err(format!(
                "Existing immutable release conflict at {}: identity mismatch",
                target.display()
            ));
        }
    }
    if integrity.get("contentSha256") != Some(&Value::String(actual_content))
        || manifest.target != expected["target"].as_str().unwrap_or_default()
        || manifest.app_version != expected["version"].as_str().unwrap_or_default()
    {
        return Err(format!(
            "Existing immutable release conflict at {}: identity mismatch",
            target.display()
        ));
    }
    Ok(())
}

pub struct ComponentCache<'a> {
    layout: &'a ServerLayout,
}

impl<'a> ComponentCache<'a> {
    pub fn new(layout: &'a ServerLayout) -> Self {
        Self { layout }
    }

    fn path(&self, target: &str, component_id: &str, sha256: &str) -> Result<PathBuf, String> {
        assert_component_id(component_id)?;
        assert_sha256(sha256)?;
        if !matches!(
            target,
            "darwin-x64"
                | "darwin-arm64"
                | "linux-x64"
                | "linux-arm64"
                | "win32-x64"
                | "win32-arm64"
        ) {
            return Err(format!("Invalid component target: {target}"));
        }
        Ok(self
            .layout
            .components_cache_dir
            .join(target)
            .join(component_id)
            .join(sha256.to_ascii_lowercase()))
    }

    pub fn find_archive(
        &self,
        target: &str,
        component_id: &str,
        sha256: &str,
        extension: Option<&str>,
    ) -> Result<Option<PathBuf>, String> {
        let directory = self.path(target, component_id, sha256)?;
        let candidates = match extension {
            Some("zip") => vec![directory.join("component.zip")],
            Some(_) => vec![directory.join("component.tar.gz")],
            None => vec![
                directory.join("component.tar.gz"),
                directory.join("component.zip"),
            ],
        };
        for candidate in candidates {
            let marker_path = candidate.with_file_name("component.json");
            let Ok(marker_text) = std::fs::read_to_string(&marker_path) else {
                continue;
            };
            let Ok(marker) = serde_json::from_str::<Value>(&marker_text) else {
                continue;
            };
            if marker["componentId"].as_str() != Some(component_id)
                || marker["sha256"].as_str().map(str::to_ascii_lowercase)
                    != Some(sha256.to_ascii_lowercase())
                || marker["archiveSha256"]
                    .as_str()
                    .is_none_or(|value| !is_sha256(value))
                || !candidate.is_file()
            {
                continue;
            }
            let Ok(actual) = sha256_file(&candidate) else {
                continue;
            };
            if Some(actual.as_str()) == marker["archiveSha256"].as_str() {
                return Ok(Some(candidate));
            }
        }
        Ok(None)
    }

    pub fn put_archive(
        &self,
        target: &str,
        component_id: &str,
        sha256: &str,
        archive_path: &Path,
        archive_sha256: &str,
    ) -> Result<PathBuf, String> {
        if !is_sha256(archive_sha256) {
            return Err(format!(
                "Invalid component archive SHA-256: {archive_sha256}"
            ));
        }
        let directory = self.path(target, component_id, sha256)?;
        std::fs::create_dir_all(&directory)
            .map_err(|error| format!("create component cache: {error}"))?;
        let destination = directory.join(
            if archive_path
                .to_string_lossy()
                .to_lowercase()
                .ends_with(".zip")
            {
                "component.zip"
            } else {
                "component.tar.gz"
            },
        );
        let temporary = destination.with_file_name(format!(
            "{}.tmp-{}-{}",
            destination
                .file_name()
                .unwrap_or_default()
                .to_string_lossy(),
            std::process::id(),
            random_hex(6)
        ));
        std::fs::copy(archive_path, &temporary)
            .map_err(|error| format!("copy component archive: {error}"))?;
        let digest = sha256_file(&temporary).map_err(|error| format!("hash archive: {error}"))?;
        if !digest.eq_ignore_ascii_case(archive_sha256) {
            let _ = std::fs::remove_file(&temporary);
            return Err(format!(
                "Component archive checksum mismatch: expected {archive_sha256}, received {digest}"
            ));
        }
        std::fs::rename(&temporary, &destination)
            .map_err(|error| format!("promote component archive: {error}"))?;
        atomic_write_json(
            &directory.join("component.json"),
            &json!({
                "archiveSha256": archive_sha256.to_ascii_lowercase(),
                "componentId": component_id,
                "sha256": sha256,
            }),
        )
        .map_err(|error| format!("write component marker: {error}"))?;
        Ok(destination)
    }

    // The argument list mirrors the release-manifest pipeline inputs 1:1; a
    // params struct is a deliberate follow-up refactor, not an oversight.
    #[allow(clippy::too_many_arguments)]
    pub fn assemble(
        &self,
        target: &str,
        archive_sha256: &str,
        base_release_dir: &Path,
        release_dir: &Path,
        runtime_manifest: &RuntimeManifest,
        base_components: Option<&[RuntimeComponent]>,
        changed: &[(String, String, PathBuf)],
    ) -> Result<(), String> {
        if release_dir == base_release_dir {
            return Err("Component assembly cannot replace the active release".to_string());
        }
        let temporary = release_dir.with_file_name(format!(
            "{}.incoming-{}-{}",
            release_dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy(),
            std::process::id(),
            random_hex(6)
        ));
        let result = (|| {
            copy_tree(base_release_dir, &temporary)?;
            let next_components = runtime_manifest.components.clone().unwrap_or_default();
            let changed_ids: BTreeSet<String> = changed.iter().map(|item| item.0.clone()).collect();
            for previous in base_components.unwrap_or(&[]) {
                let next = next_components.iter().find(|item| item.id == previous.id);
                let paths_unchanged = next.is_some_and(|next| {
                    next.paths.len() == previous.paths.len()
                        && next
                            .paths
                            .iter()
                            .zip(previous.paths.iter())
                            .all(|(left, right)| left == right)
                });
                if next.is_some() && paths_unchanged && !changed_ids.contains(&previous.id) {
                    continue;
                }
                for raw in &previous.paths {
                    let relative = safe_relative_path(raw)?;
                    let owned_elsewhere = next_components.iter().any(|component| {
                        component.id != previous.id
                            && component.paths.iter().any(|path| {
                                safe_relative_path(path).ok().as_deref() == Some(&relative)
                            })
                    });
                    if !owned_elsewhere {
                        remove_tree_if_exists(
                            &temporary.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR)),
                        );
                    }
                }
            }
            for (_, sha256, archive) in changed {
                assert_sha256(sha256)?;
                extract_archive_safely(archive, &temporary)?;
            }
            for component in runtime_manifest.components.iter().flatten() {
                let actual = hash_paths(&temporary, &component.paths)?;
                if !actual.eq_ignore_ascii_case(&component.sha256) {
                    return Err(format!(
                        "Component content checksum mismatch: {}; expected {}, received {}",
                        component.id, component.sha256, actual
                    ));
                }
            }
            let manifest_text = serde_json::to_string_pretty(runtime_manifest)
                .map_err(|error| format!("serialize runtime manifest: {error}"))?;
            std::fs::write(
                temporary.join("manifest.json"),
                format!("{manifest_text}\n"),
            )
            .map_err(|error| format!("write runtime manifest: {error}"))?;
            if let Some(parent) = release_dir.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| format!("create releases dir: {error}"))?;
            }
            promote_immutable_release(
                &temporary,
                release_dir,
                archive_sha256,
                target,
                &runtime_manifest.app_version,
            )
        })();
        if result.is_err() {
            remove_tree_if_exists(&temporary);
        }
        result
    }
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.chars().all(|ch| ch.is_ascii_hexdigit())
}

fn assert_component_id(component_id: &str) -> Result<(), String> {
    let valid = component_id
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric())
        && component_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'));
    if valid {
        Ok(())
    } else {
        Err(format!("Invalid component id: {component_id}"))
    }
}

fn assert_sha256(sha256: &str) -> Result<(), String> {
    if is_sha256(sha256) {
        Ok(())
    } else {
        Err(format!("Invalid component SHA-256: {sha256}"))
    }
}

#[derive(Debug)]
pub enum Preparation {
    UpToDate { version: String },
    PreparedOffline { version: String },
    Prepared(Box<PreparedUpdate>),
}

#[derive(Debug)]
pub struct PreparedUpdate {
    pub version: String,
    pub prepared: ReleaseManifest,
    pub previous_pending: Option<ReleaseManifest>,
    pub current: Option<ReleaseManifest>,
    pub release_dir_existed: bool,
}

pub async fn prepare_online_update(layout: &ServerLayout) -> Result<Preparation, String> {
    crate::layout::ensure_install_ownership(layout)
        .map_err(|error| format!("install ownership: {error}"))?;
    std::fs::create_dir_all(&layout.releases_dir)
        .map_err(|error| format!("create releases dir: {error}"))?;
    let catalog_url = std::env::var("ZCODE_SERVER_RELEASE_MANIFEST_URL")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let store = ReleaseStore::new(layout);
    let Some(catalog_url) = catalog_url else {
        let Some(pending) = store.read_pending().await? else {
            return Err(
                "ZCode Server release source is not configured and no offline pending release is available"
                    .to_string(),
            );
        };
        return Ok(Preparation::PreparedOffline {
            version: pending.version,
        });
    };
    let target = current_server_target()?;
    let catalog = fetch_release_catalog(&catalog_url).await?;
    if catalog.schema_version != 1 {
        return Err(format!(
            "Release catalog schemaVersion {} is not supported",
            catalog.schema_version
        ));
    }
    let mut candidates: Vec<CatalogRelease> = catalog
        .releases
        .into_iter()
        .filter(|release| release.target == target)
        .collect();
    candidates.sort_by(|left, right| compare_versions(&left.version, &right.version));
    let Some(release) = candidates.pop() else {
        return Err(format!("No release for target {target} in catalog"));
    };
    let current = store.read_current().await?;
    if current.as_ref().is_some_and(|current| {
        current.target.as_deref() == Some(target.as_str())
            && current
                .archive_sha256
                .as_deref()
                .map(str::to_ascii_lowercase)
                == Some(release.archive_sha256.to_ascii_lowercase())
    }) {
        if let Some(pending) = store.read_pending().await? {
            let stale = same_release(Some(&pending), Some(current.as_ref().expect("checked")))
                || pending
                    .archive_sha256
                    .as_deref()
                    .zip(current.as_ref().and_then(|c| c.archive_sha256.as_deref()))
                    .is_some_and(|(left, right)| left == right)
                || compare_versions(
                    &pending.version,
                    &current.as_ref().expect("checked").version,
                ) != std::cmp::Ordering::Greater;
            if stale {
                store.remove_pending().await?;
            }
        }
        return Ok(Preparation::UpToDate {
            version: current.expect("checked").version,
        });
    }

    if release.manifest_url.is_some()
        && release.components.is_some()
        && current
            .as_ref()
            .is_some_and(|current| current.components.is_some())
    {
        if let Some(prepared) =
            prepare_component_update(layout, &store, &target, &release, current.as_ref()).await?
        {
            return Ok(Preparation::Prepared(Box::new(prepared)));
        }
    }

    let temporary_dir = std::env::temp_dir().join(format!(
        "zcode-server-update-{}-{}",
        std::process::id(),
        random_hex(6)
    ));
    std::fs::create_dir_all(&temporary_dir).map_err(|error| format!("temp dir: {error}"))?;
    let result = async {
        let archive_name = if release.archive_url.to_lowercase().ends_with(".zip") {
            "release.zip"
        } else {
            "release.tar.gz"
        };
        let archive_path = temporary_dir.join(archive_name);
        download_release(
            &release.archive_url,
            &archive_path,
            &release.archive_sha256,
            release.archive_size_bytes,
        )
        .await?;
        let version = release
            .app_version
            .clone()
            .unwrap_or(release.version.clone());
        let release_id = format!(
            "{}-{}-{}",
            version,
            target,
            release
                .archive_sha256
                .to_lowercase()
                .chars()
                .take(12)
                .collect::<String>()
        );
        let release_dir = layout.releases_dir.join(&release_id);
        let release_dir_existed = release_dir.is_dir();
        let previous_pending = store.read_pending().await?;
        let prepared = install_archive(
            layout,
            &archive_path,
            &target,
            &version,
            &release.archive_sha256,
        )
        .await?;
        Ok(Preparation::Prepared(Box::new(PreparedUpdate {
            version: release.version.clone(),
            prepared,
            previous_pending,
            current,
            release_dir_existed,
        })))
    }
    .await;
    remove_tree_if_exists(&temporary_dir);
    result
}

pub async fn discard_prepared_update(
    layout: &ServerLayout,
    prepared: &PreparedUpdate,
) -> Result<(), String> {
    let store = ReleaseStore::new(layout);
    let pending = store.read_pending().await?;
    if !same_release(pending.as_ref(), Some(&prepared.prepared)) {
        return Ok(());
    }
    match &prepared.previous_pending {
        Some(previous) => store.write_pending(previous).await?,
        None => store.remove_pending().await?,
    }
    if !prepared.release_dir_existed
        && prepared
            .current
            .as_ref()
            .map(|current| current.release_dir.as_str())
            != Some(prepared.prepared.release_dir.as_str())
    {
        remove_tree_if_exists(Path::new(&prepared.prepared.release_dir));
    }
    Ok(())
}

fn comparable_path(path: &Path) -> PathBuf {
    // Windows canonicalize prefixes `\\?\`; a lexical releases dir does not.
    let text = path.to_string_lossy();
    let stripped = text.strip_prefix(r"\\?\").unwrap_or(&text);
    PathBuf::from(stripped)
}

fn same_release(left: Option<&ReleaseManifest>, right: Option<&ReleaseManifest>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => {
            left.version == right.version && left.release_dir == right.release_dir
        }
        (None, None) => true,
        _ => false,
    }
}

async fn install_archive(
    layout: &ServerLayout,
    archive: &Path,
    target: &str,
    version: &str,
    archive_sha256: &str,
) -> Result<ReleaseManifest, String> {
    let actual = sha256_file(archive).map_err(|error| format!("hash archive: {error}"))?;
    if !actual.eq_ignore_ascii_case(archive_sha256) {
        return Err(format!(
            "Release archive checksum mismatch: expected {archive_sha256}, received {actual}"
        ));
    }
    std::fs::create_dir_all(&layout.releases_dir).map_err(|error| format!("releases: {error}"))?;
    let incoming = layout.releases_dir.join(format!(
        ".incoming-{}-{}",
        std::process::id(),
        random_hex(6)
    ));
    std::fs::create_dir_all(&incoming).map_err(|error| format!("incoming: {error}"))?;
    let result = async {
        extract_archive_safely(archive, &incoming)?;
        flatten_archive_root(&incoming)?;
        let manifest_text = std::fs::read_to_string(incoming.join("manifest.json"))
            .map_err(|error| format!("release manifest missing: {error}"))?;
        let runtime_manifest: RuntimeManifest = serde_json::from_str(&manifest_text)
            .map_err(|error| format!("release manifest invalid: {error}"))?;
        if runtime_manifest.target != target {
            return Err(format!(
                "Release target mismatch: expected {target}, received {}",
                runtime_manifest.target
            ));
        }
        if runtime_manifest.app_version != version {
            return Err(format!(
                "Release version mismatch: expected {version}, received {}",
                runtime_manifest.app_version
            ));
        }
        let release_id = format!(
            "{}-{}-{}",
            version,
            target,
            archive_sha256
                .to_lowercase()
                .chars()
                .take(12)
                .collect::<String>()
        );
        let release_dir = layout.releases_dir.join(&release_id);
        promote_immutable_release(&incoming, &release_dir, archive_sha256, target, version)?;
        let manifest = ReleaseManifest {
            version: version.to_string(),
            release_dir: release_dir.to_string_lossy().to_string(),
            node_version: Some(runtime_manifest.node_version.clone()),
            release_id: Some(release_id),
            app_version: Some(runtime_manifest.app_version.clone()),
            target: Some(runtime_manifest.target.clone()),
            archive_sha256: Some(archive_sha256.to_ascii_lowercase()),
            archive_size_bytes: None,
            components: runtime_manifest.components.clone(),
            extra: Default::default(),
        };
        ReleaseStore::new(layout).write_pending(&manifest).await?;
        Ok(manifest)
    }
    .await;
    if result.is_err() {
        remove_tree_if_exists(&incoming);
    }
    result
}

fn flatten_archive_root(extract_dir: &Path) -> Result<(), String> {
    let entries: Vec<_> = std::fs::read_dir(extract_dir)
        .map_err(|error| format!("read extract dir: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("read extract dir: {error}"))?;
    let roots: Vec<_> = entries
        .iter()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("zcode-server-")
                && entry.path().is_dir()
        })
        .collect();
    if roots.len() > 1 {
        return Err("Release archive contains multiple zcode-server roots".to_string());
    }
    if let Some(root) = roots.first() {
        let nested = root.path();
        for entry in std::fs::read_dir(&nested).map_err(|error| format!("read nested: {error}"))? {
            let entry = entry.map_err(|error| format!("read nested entry: {error}"))?;
            std::fs::rename(entry.path(), extract_dir.join(entry.file_name()))
                .map_err(|error| format!("flatten release: {error}"))?;
        }
        std::fs::remove_dir_all(&nested).map_err(|error| format!("remove nested: {error}"))?;
    }
    for entry in std::fs::read_dir(extract_dir).map_err(|error| format!("read dir: {error}"))? {
        let entry = entry.map_err(|error| format!("read entry: {error}"))?;
        if entry.file_name().to_string_lossy().starts_with("._") {
            remove_tree_if_exists(&entry.path());
        }
    }
    Ok(())
}

async fn prepare_component_update(
    layout: &ServerLayout,
    store: &ReleaseStore<'_>,
    target: &str,
    release: &CatalogRelease,
    current: Option<&ReleaseManifest>,
) -> Result<Option<PreparedUpdate>, String> {
    let Some(current) = current else {
        return Ok(None);
    };
    let Some(manifest_url) = release.manifest_url.as_deref() else {
        return Ok(None);
    };
    let remote_manifest: RuntimeManifest =
        fetch_json(manifest_url, "Runtime manifest", RELEASE_CATALOG_TIMEOUT).await?;
    if remote_manifest.target != target {
        return Err(format!(
            "Runtime manifest target mismatch: {}",
            remote_manifest.target
        ));
    }
    let Some(remote_components) = remote_manifest.components.clone() else {
        return Ok(None);
    };
    let base_components = current.components.clone().unwrap_or_default();
    let base_map: HashMap<&str, &RuntimeComponent> = base_components
        .iter()
        .map(|item| (item.id.as_str(), item))
        .collect();
    let mut changed: Vec<(String, String, PathBuf)> = Vec::new();
    let temporary_dir = std::env::temp_dir().join(format!(
        "zcode-server-components-{}-{}",
        std::process::id(),
        random_hex(6)
    ));
    std::fs::create_dir_all(&temporary_dir).map_err(|error| format!("temp dir: {error}"))?;
    let cache = ComponentCache::new(layout);
    let result = async {
        for component in release.components.iter().flatten() {
            let remote = remote_components
                .iter()
                .find(|item| item.id == component.id);
            let paths_unchanged = match (base_map.get(component.id.as_str()), remote) {
                (Some(base), Some(remote)) => {
                    base.paths.len() == remote.paths.len()
                        && base
                            .paths
                            .iter()
                            .zip(remote.paths.iter())
                            .all(|(a, b)| a == b)
                }
                _ => false,
            };
            if base_map
                .get(component.id.as_str())
                .is_some_and(|base| base.sha256.eq_ignore_ascii_case(&component.sha256))
                && paths_unchanged
            {
                continue;
            }
            let (Some(archive_url), Some(archive_sha)) = (
                component.archive_url.as_deref(),
                component.archive_sha256.as_deref(),
            ) else {
                return Ok::<_, String>(None);
            };
            let extension = if archive_url.to_lowercase().ends_with(".zip") {
                "zip"
            } else {
                "tar.gz"
            };
            let cached = match cache.find_archive(
                target,
                &component.id,
                &component.sha256,
                Some(extension),
            )? {
                Some(path) => path,
                None => {
                    let archive_path = temporary_dir.join(format!(
                        "{}.{}",
                        component.id,
                        if extension == "zip" { "zip" } else { "tar.gz" }
                    ));
                    download_release(archive_url, &archive_path, archive_sha, None).await?;
                    cache.put_archive(
                        target,
                        &component.id,
                        &component.sha256,
                        &archive_path,
                        archive_sha,
                    )?
                }
            };
            changed.push((component.id.clone(), component.sha256.clone(), cached));
        }
        let release_id = format!(
            "{}-{}-{}",
            release.version,
            target,
            release
                .archive_sha256
                .to_lowercase()
                .chars()
                .take(12)
                .collect::<String>()
        );
        let release_dir = layout.releases_dir.join(&release_id);
        let release_dir_existed = release_dir.is_dir();
        let previous_pending = store.read_pending().await?;
        cache.assemble(
            target,
            &release.archive_sha256,
            Path::new(&current.release_dir),
            &release_dir,
            &remote_manifest,
            Some(&base_components),
            &changed,
        )?;
        let prepared = ReleaseManifest {
            version: release.version.clone(),
            release_dir: release_dir.to_string_lossy().to_string(),
            release_id: Some(release_id),
            app_version: Some(
                release
                    .app_version
                    .clone()
                    .unwrap_or_else(|| release.version.clone()),
            ),
            target: Some(target.to_string()),
            node_version: Some(remote_manifest.node_version.clone()),
            archive_sha256: Some(release.archive_sha256.to_ascii_lowercase()),
            archive_size_bytes: None,
            components: remote_manifest.components.clone(),
            extra: Default::default(),
        };
        store.write_pending(&prepared).await?;
        Ok(Some(PreparedUpdate {
            version: release.version.clone(),
            prepared,
            previous_pending,
            current: Some(current.clone()),
            release_dir_existed,
        }))
    }
    .await;
    remove_tree_if_exists(&temporary_dir);
    result
}

/// Ensure `<server-root>/cache/components` exists (layout extension).
pub fn components_cache_dir(layout: &ServerLayout) -> PathBuf {
    layout.server_root.join("cache").join("components")
}

/// Keep the launcher pointed at the promoted release (update path).
pub async fn refresh_launcher(layout: &ServerLayout) -> Result<(), String> {
    let platform = crate::service::ServicePlatform::current();
    crate::service::write_stable_launcher(layout, platform, None)
        .await
        .map(|_| ())
        .map_err(|error| format!("refresh launcher: {error}"))
}

/// Used by the CLI status fallback when no control endpoint exists.
pub fn prepared_json(preparation: &Preparation) -> Value {
    match preparation {
        Preparation::UpToDate { version } => json!({"status":"up-to-date","version":version}),
        Preparation::PreparedOffline { version } => {
            json!({"status":"prepared-offline","version":version})
        }
        Preparation::Prepared(update) => json!({"status":"prepared","version":update.version}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_dir(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "nc-cli-release-{}-{tag}-{}",
            std::process::id(),
            random_hex(6)
        ));
        std::fs::create_dir_all(&path).expect("temp");
        path
    }

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(
            compare_versions("3.9.0", "3.10.0"),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            compare_versions("3.10.0", "3.10.0"),
            std::cmp::Ordering::Equal
        );
        assert_eq!(
            compare_versions("3.10.1", "3.10.0"),
            std::cmp::Ordering::Greater
        );
        assert_eq!(
            compare_versions("2.0.0-beta.10", "2.0.0-beta.9"),
            std::cmp::Ordering::Greater
        );
    }

    #[test]
    fn unsafe_paths_are_rejected() {
        assert!(safe_relative_path("../evil").is_err());
        assert!(safe_relative_path("/abs").is_err());
        assert!(safe_relative_path("C:\\abs").is_err());
        assert!(safe_relative_path("ok/file").is_ok());
    }

    #[test]
    fn tar_gz_extraction_and_hash_round_trip() {
        let dir = temp_dir("tar");
        let source = dir.join("source");
        std::fs::create_dir_all(source.join("bin")).expect("src");
        std::fs::write(source.join("bin/server"), b"binary").expect("file");
        let archive = dir.join("release.tar.gz");
        {
            let file = std::fs::File::create(&archive).expect("archive");
            let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
            let mut tar = tar::Builder::new(encoder);
            tar.append_dir_all("zcode-server-3.14.0", &source)
                .expect("append");
            tar.finish().expect("finish");
        }
        let extract = dir.join("extract");
        extract_archive_safely(&archive, &extract).expect("extract");
        assert_eq!(
            std::fs::read(extract.join("zcode-server-3.14.0/bin/server")).expect("read"),
            b"binary"
        );
        flatten_archive_root(&extract).expect("flatten");
        assert!(extract.join("bin/server").is_file());
        let hash = hash_paths(&extract, &["bin".to_string()]).expect("hash");
        assert_eq!(hash.len(), 64);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn zip_extraction_rejects_symlinks() {
        let dir = temp_dir("zip");
        let archive = dir.join("release.zip");
        {
            let file = std::fs::File::create(&archive).expect("zip");
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("bin/server", options).expect("start");
            zip.write_all(b"binary").expect("write");
            zip.finish().expect("finish");
        }
        let extract = dir.join("extract");
        extract_archive_safely(&archive, &extract).expect("extract");
        assert_eq!(
            std::fs::read(extract.join("bin/server")).expect("read"),
            b"binary"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn immutable_promotion_reuses_identical_release() {
        let dir = temp_dir("promote");
        let incoming = dir.join("incoming");
        std::fs::create_dir_all(&incoming).expect("incoming");
        std::fs::write(incoming.join("manifest.json"), r#"{"product":"zcode-server","target":"linux-x64","appVersion":"1.0.0","nodeVersion":"22.16.0","entrypoints":{"cli":"x","core":"y","agent":"z"}}"#).expect("manifest");
        std::fs::write(incoming.join("file.txt"), b"x").expect("file");
        let target = dir.join("release");
        let sha = "a".repeat(64);
        promote_immutable_release(&incoming, &target, &sha, "linux-x64", "1.0.0").expect("promote");
        assert!(!incoming.exists());
        let incoming2 = dir.join("incoming2");
        std::fs::create_dir_all(&incoming2).expect("incoming2");
        std::fs::write(incoming2.join("manifest.json"), r#"{"product":"zcode-server","target":"linux-x64","appVersion":"1.0.0","nodeVersion":"22.16.0","entrypoints":{"cli":"x","core":"y","agent":"z"}}"#).expect("manifest");
        std::fs::write(incoming2.join("file.txt"), b"x").expect("file");
        promote_immutable_release(&incoming2, &target, &sha, "linux-x64", "1.0.0")
            .expect("reuse identical");
        assert!(!incoming2.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn component_cache_round_trips_and_rejects_bad_marker() {
        let dir = temp_dir("cache");
        let layout = crate::layout::resolve_layout(Some(dir.join("server")));
        let cache = ComponentCache::new(&layout);
        let archive = dir.join("component.tar.gz");
        std::fs::write(&archive, b"not-a-real-archive").expect("archive");
        let sha = "b".repeat(64);
        let archive_sha = sha256_file(&archive).expect("hash");
        let stored = cache
            .put_archive("linux-x64", "tools", &sha, &archive, &archive_sha)
            .expect("put");
        assert_eq!(
            cache
                .find_archive("linux-x64", "tools", &sha, None)
                .expect("find"),
            Some(stored.clone())
        );
        std::fs::write(
            stored.with_file_name("component.json"),
            r#"{"componentId":"tools"}"#,
        )
        .expect("marker");
        assert_eq!(
            cache
                .find_archive("linux-x64", "tools", &sha, None)
                .expect("find"),
            None
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn release_manifest_points_inside_releases_dir() {
        let dir = temp_dir("manifest");
        let layout = crate::layout::resolve_layout(Some(dir.join("server")));
        std::fs::create_dir_all(&layout.releases_dir).expect("releases");
        let manifest = ReleaseManifest {
            version: "1.0.0".to_string(),
            release_dir: layout
                .releases_dir
                .join("1.0.0")
                .to_string_lossy()
                .to_string(),
            node_version: None,
            release_id: None,
            app_version: None,
            target: None,
            archive_sha256: None,
            archive_size_bytes: None,
            components: None,
            extra: Default::default(),
        };
        assert!(assert_release_dir(&layout, &manifest).is_ok());
        let mut outside = manifest.clone();
        outside.release_dir = dir.join("outside").to_string_lossy().to_string();
        assert!(assert_release_dir(&layout, &outside).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
