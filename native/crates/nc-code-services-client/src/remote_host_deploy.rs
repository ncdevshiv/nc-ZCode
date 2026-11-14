//! Remote host installation for WSL/Docker.
//!
//! The supervisor can run a host only if the binary exists inside the target.
//! This module uploads the local `zcode-server` into
//! `<home>/.nc-code/host/zcode-server`, writes a `manifest.json` with the
//! version and SHA-256, and is idempotent: a target whose manifest hash matches
//! the local binary is not uploaded again.
//!
//! Transport note: the install script is executed from a file (WSL: the Windows
//! temp file through `/mnt/<drive>`; Docker: `docker cp` + `docker exec`), never
//! from an argv string. Windows `wsl.exe` rewrites `$…` inside its command
//! argument, which silently emptied shell variables and broke a direct
//! `sh -lc "<script>"` upload. The script file keeps shell semantics intact.
//!
//! TS reference: `packages/server/src/remote/deploy.ts` and the per-backend
//! `upload`/`exec` methods. The observable contract is the same: versioned,
//! checksum-verified host files, atomic replace (temp + rename), never a
//! half-written executable.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use nc_code_service_core::ServiceError;
use serde_json::json;

const REMOTE_SUBDIR: &str = ".nc-code/host";
const BINARY_NAME: &str = "zcode-server";
const MANIFEST_NAME: &str = "manifest.json";
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(300);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledHost {
    /// Absolute remote path.
    pub path: String,
    pub version: String,
    pub sha256: String,
    /// False when the target already had the same checksum.
    pub uploaded: bool,
}

/// Local host binary version. `zcode-server` and this crate share the workspace
/// version, so the manifest identifies the deployed build.
pub fn host_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Streamed hash (do not load a large host binary into memory twice).
pub fn sha256_file(path: &Path) -> Result<String, ServiceError> {
    use sha2::{Digest, Sha256};
    let mut file = open_source(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| {
            ServiceError::named(
                "RemoteSourceUnavailable",
                format!("read remote host source {}: {error}", path.display()),
            )
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn open_source(path: &Path) -> Result<std::fs::File, ServiceError> {
    std::fs::File::open(path).map_err(|error| {
        ServiceError::named(
            "RemoteSourceUnavailable",
            format!("read remote host source {}: {error}", path.display()),
        )
    })
}

fn sh_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

/// Install script (executed from a file, so `$tmp` works). Contents arrive on
/// stdin via `cat >`, keeping shell interpolation away from the binary.
fn install_script(home: &str, version: &str, sha256: &str) -> String {
    let dir = format!("{}/{REMOTE_SUBDIR}", home.trim_end_matches('/'));
    let manifest = json!({
        "version": version,
        "sha256": sha256,
        "binary": BINARY_NAME,
        "installedAt": chrono::Utc::now().timestamp_millis(),
    });
    let nonce = format!(
        "{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    );
    format!(
        "set -eu\n\
         mkdir -p {dir}\n\
         tmp=\"{dir}/.{BINARY_NAME}.tmp.{nonce}\"\n\
         cat > \"$tmp\"\n\
         chmod 755 \"$tmp\"\n\
         mv -f \"$tmp\" \"{dir}/{BINARY_NAME}\"\n\
         printf '%s' {manifest} > \"{dir}/{MANIFEST_NAME}\"\n\
         printf '%s\\n' \"{dir}/{BINARY_NAME}\"\n",
        manifest = sh_quote(&manifest.to_string()),
    )
}

fn manifest_path(home: &str) -> String {
    format!(
        "{}/{REMOTE_SUBDIR}/{MANIFEST_NAME}",
        home.trim_end_matches('/')
    )
}

fn binary_path(home: &str) -> String {
    format!(
        "{}/{REMOTE_SUBDIR}/{BINARY_NAME}",
        home.trim_end_matches('/')
    )
}

fn parse_manifest(raw: &str, local_sha: &str, version: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(raw.trim())
        .map(|manifest| {
            manifest["sha256"].as_str() == Some(local_sha)
                && manifest["version"].as_str() == Some(version)
        })
        .unwrap_or(false)
}

fn temp_script(contents: &str) -> Result<PathBuf, ServiceError> {
    let path = std::env::temp_dir().join(format!(
        "nc-host-install-{}-{}.sh",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::write(&path, contents).map_err(|error| {
        ServiceError::named(
            "RemoteSourceUnavailable",
            format!("write install script {}: {error}", path.display()),
        )
    })?;
    Ok(path)
}

/// `C:\Users\x\Temp\a.sh` -> `/mnt/c/Users/x/Temp/a.sh` (WSL drvfs mount).
pub fn windows_path_to_wsl(path: &Path) -> Option<String> {
    let text = path.to_string_lossy().replace('\\', "/");
    let bytes = text.as_bytes();
    if bytes.len() < 3 || bytes[1] != b':' || bytes[2] != b'/' {
        return None;
    }
    let drive = (bytes[0] as char).to_ascii_lowercase();
    Some(format!("/mnt/{drive}{}", &text[2..]))
}

fn run_remote(
    program: &str,
    args: &[String],
    stdin: Option<&mut std::fs::File>,
    timeout: Duration,
) -> Result<Output, ServiceError> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin.is_some() {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    let mut child = command.spawn().map_err(|error| {
        ServiceError::named(
            "RemoteSourceUnavailable",
            format!("spawn {program}: {error}"),
        )
    })?;
    if let (Some(source), Some(mut pipe)) = (stdin, child.stdin.take()) {
        if let Err(error) = std::io::copy(source, &mut pipe) {
            drop(pipe);
            let stderr = child
                .wait_with_output()
                .map(|output| String::from_utf8_lossy(&output.stderr).trim().to_string())
                .unwrap_or_default();
            return Err(ServiceError::named(
                "RemoteSourceUnavailable",
                format!("upload to {program} failed: {error}; stderr: {stderr}"),
            ));
        }
    }
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ServiceError::named(
                    "RemoteSourceUnavailable",
                    format!("{program} timed out"),
                ));
            }
            Err(error) => {
                return Err(ServiceError::named(
                    "RemoteSourceUnavailable",
                    format!("wait {program}: {error}"),
                ))
            }
        }
    }
    child.wait_with_output().map_err(|error| {
        ServiceError::named(
            "RemoteSourceUnavailable",
            format!("collect {program} output: {error}"),
        )
    })
}

fn wsl_program() -> String {
    std::env::var("ZCODE_WSL_BIN").unwrap_or_else(|_| "wsl.exe".to_string())
}

fn docker_program() -> String {
    std::env::var("ZCODE_DOCKER_BIN").unwrap_or_else(|_| "docker".to_string())
}

fn command_output(
    program: &str,
    args: &[String],
    timeout: Duration,
) -> Result<Output, ServiceError> {
    run_remote(program, args, None, timeout)
}

/// `wsl.exe … -- sh -lc "cd; pwd"` (no `$` in the argv; `wsl.exe` rewrites them).
pub fn wsl_home(distro: Option<&str>, user: Option<&str>) -> Result<String, ServiceError> {
    let args = crate::remote_registry::wsl_host_args(
        distro,
        user,
        &["sh".to_string(), "-lc".to_string(), "cd; pwd".to_string()],
    );
    let output = command_output(&wsl_program(), &args, COMMAND_TIMEOUT)?;
    let home = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() || home.is_empty() || !home.starts_with('/') {
        return Err(ServiceError::named(
            "RemoteSourceUnavailable",
            format!(
                "resolve WSL home failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }
    Ok(home)
}

/// `docker exec <container> sh -lc "cd; pwd"` (no `$`).
pub fn docker_home(container: &str) -> Result<String, ServiceError> {
    let args = crate::remote_registry::docker_host_args(
        container,
        &["sh".to_string(), "-lc".to_string(), "cd; pwd".to_string()],
    );
    let output = command_output(&docker_program(), &args, COMMAND_TIMEOUT)?;
    let home = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() || home.is_empty() || !home.starts_with('/') {
        return Err(ServiceError::named(
            "RemoteSourceUnavailable",
            format!(
                "resolve docker home failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }
    Ok(home)
}

/// Install the local host binary into a WSL distro (idempotent by SHA-256).
pub fn install_host_in_wsl(
    source: &Path,
    distro: Option<&str>,
    user: Option<&str>,
) -> Result<InstalledHost, ServiceError> {
    let sha256 = sha256_file(source)?;
    let version = host_version();
    let home = wsl_home(distro, user)?;

    let read_args = crate::remote_registry::wsl_host_args(
        distro,
        user,
        &["cat".to_string(), manifest_path(&home)],
    );
    let existing = command_output(&wsl_program(), &read_args, COMMAND_TIMEOUT)
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).to_string())
        .filter(|raw| parse_manifest(raw, &sha256, version));
    if existing.is_some() {
        return Ok(InstalledHost {
            path: binary_path(&home),
            version: version.to_string(),
            sha256,
            uploaded: false,
        });
    }

    let script = install_script(&home, version, &sha256);
    let local = temp_script(&script)?;
    let script_path = windows_path_to_wsl(&local).ok_or_else(|| {
        ServiceError::named(
            "RemoteSourceUnavailable",
            "WSL install requires a Windows temp path on a drive mount",
        )
    })?;
    let args =
        crate::remote_registry::wsl_host_args(distro, user, &["sh".to_string(), script_path]);
    let mut file = open_source(source)?;
    let output = run_remote(&wsl_program(), &args, Some(&mut file), UPLOAD_TIMEOUT);
    let _ = std::fs::remove_file(&local);
    let output = output?;
    if !output.status.success() {
        return Err(ServiceError::named(
            "RemoteSourceUnavailable",
            format!(
                "install remote host failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }
    let path = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .last()
        .map(str::to_string)
        .filter(|line| line.ends_with(BINARY_NAME))
        .ok_or_else(|| {
            ServiceError::named(
                "RemoteSourceUnavailable",
                "install remote host did not report the target path",
            )
        })?;
    Ok(InstalledHost {
        path,
        version: version.to_string(),
        sha256,
        uploaded: true,
    })
}

/// Install the local host binary into a running Docker container.
pub fn install_host_in_docker(
    source: &Path,
    container: &str,
) -> Result<InstalledHost, ServiceError> {
    let container = container.trim();
    if container.is_empty() {
        return Err(ServiceError::invalid_params(
            "target.container is required for docker",
        ));
    }
    let sha256 = sha256_file(source)?;
    let version = host_version();
    let home = docker_home(container)?;

    let read_args = crate::remote_registry::docker_host_args(
        container,
        &["cat".to_string(), manifest_path(&home)],
    );
    let existing = command_output(&docker_program(), &read_args, COMMAND_TIMEOUT)
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).to_string())
        .filter(|raw| parse_manifest(raw, &sha256, version));
    if existing.is_some() {
        return Ok(InstalledHost {
            path: binary_path(&home),
            version: version.to_string(),
            sha256,
            uploaded: false,
        });
    }

    let script = install_script(&home, version, &sha256);
    let local = temp_script(&script)?;
    let remote_script = format!("/tmp/nc-host-install-{}.sh", std::process::id());
    let copy_args = docker_copy_args(&local, container, &remote_script);
    let copied = command_output(&docker_program(), &copy_args, COMMAND_TIMEOUT);
    let copied = match copied {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(ServiceError::named(
            "RemoteSourceUnavailable",
            format!(
                "copy install script into docker failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        )),
        Err(error) => Err(error),
    };
    if let Err(error) = copied {
        let _ = std::fs::remove_file(&local);
        return Err(error);
    }

    let exec_args = crate::remote_registry::docker_host_args(
        container,
        &["sh".to_string(), remote_script.clone()],
    );
    let mut file = open_source(source)?;
    let output = run_remote(
        &docker_program(),
        &exec_args,
        Some(&mut file),
        UPLOAD_TIMEOUT,
    );
    let cleanup_args = crate::remote_registry::docker_host_args(
        container,
        &["rm".to_string(), "-f".to_string(), remote_script],
    );
    let _ = command_output(&docker_program(), &cleanup_args, COMMAND_TIMEOUT);
    let _ = std::fs::remove_file(&local);
    let output = output?;
    if !output.status.success() {
        return Err(ServiceError::named(
            "RemoteSourceUnavailable",
            format!(
                "install remote host failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }
    let path = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .last()
        .map(str::to_string)
        .filter(|line| line.ends_with(BINARY_NAME))
        .ok_or_else(|| {
            ServiceError::named(
                "RemoteSourceUnavailable",
                "install remote host did not report the target path",
            )
        })?;
    Ok(InstalledHost {
        path,
        version: version.to_string(),
        sha256,
        uploaded: true,
    })
}

fn docker_copy_args(local: &Path, container: &str, remote: &str) -> Vec<String> {
    vec![
        "cp".to_string(),
        local.to_string_lossy().to_string(),
        format!("{}:{remote}", container.trim()),
    ]
}

/// Candidate local path for the deployable host binary. `ZCODE_REMOTE_HOST_SOURCE`
/// overrides. A Windows desktop does not auto-deploy its own `.exe` into
/// WSL/Docker (those run Linux); the packaging step must provide that binary.
pub fn default_host_source() -> Option<PathBuf> {
    if let Ok(value) = std::env::var("ZCODE_REMOTE_HOST_SOURCE") {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Some(path);
        }
    }
    if cfg!(windows) {
        return None;
    }
    let exe_name = "zcode-server";
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(exe_name));
        }
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest_dir.join("../../target/debug").join(exe_name));
    candidates.push(manifest_dir.join("../../target/release").join(exe_name));
    candidates.into_iter().find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_the_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn install_script_is_atomic_versioned_and_checksum_aware() {
        let script = install_script("/home/dev", "3.14.0", "abc123");
        assert!(script.contains("mkdir -p /home/dev/.nc-code/host"));
        assert!(script.contains("cat > \"$tmp\""));
        assert!(script.contains("chmod 755 \"$tmp\""));
        assert!(script.contains("mv -f \"$tmp\" \"/home/dev/.nc-code/host/zcode-server\""));
        assert!(script.contains("\"version\":\"3.14.0\""));
        assert!(script.contains("\"sha256\":\"abc123\""));
        assert!(script.contains("printf '%s\\n' \"/home/dev/.nc-code/host/zcode-server\""));
    }

    #[test]
    fn manifest_parser_requires_version_and_hash() {
        let raw = json!({
            "version": host_version(),
            "sha256": "deadbeef",
            "binary": "zcode-server"
        })
        .to_string();
        assert!(parse_manifest(&raw, "deadbeef", host_version()));
        assert!(!parse_manifest(&raw, "other", host_version()));
        assert!(!parse_manifest(&raw, "deadbeef", "0.0.0"));
        assert!(!parse_manifest("not json", "deadbeef", host_version()));
    }

    #[test]
    fn wsl_and_docker_install_argv_are_ts_shaped() {
        let wsl = crate::remote_registry::wsl_host_args(
            Some("Ubuntu-24.04"),
            Some("dev"),
            &["sh".to_string(), "/mnt/c/x.sh".to_string()],
        );
        assert_eq!(
            wsl,
            vec!["-d", "Ubuntu-24.04", "-u", "dev", "--", "sh", "/mnt/c/x.sh"]
        );
        let docker = crate::remote_registry::docker_host_args(
            "box",
            &["sh".to_string(), "/tmp/x.sh".to_string()],
        );
        assert_eq!(docker, vec!["exec", "-i", "box", "sh", "/tmp/x.sh"]);
        let copy = docker_copy_args(Path::new("C:/Temp/x.sh"), "box", "/tmp/x.sh");
        assert_eq!(copy, vec!["cp", "C:/Temp/x.sh", "box:/tmp/x.sh"]);
    }

    #[test]
    fn windows_paths_map_onto_the_wsl_drvfs_mount() {
        assert_eq!(
            windows_path_to_wsl(Path::new("C:\\Users\\dev\\Temp\\a.sh")).as_deref(),
            Some("/mnt/c/Users/dev/Temp/a.sh")
        );
        assert_eq!(
            windows_path_to_wsl(Path::new("G:/ZCode-main/x.sh")).as_deref(),
            Some("/mnt/g/ZCode-main/x.sh")
        );
        assert_eq!(windows_path_to_wsl(Path::new("/tmp/a.sh")), None);
    }

    #[test]
    fn sh_quote_escapes_single_quotes() {
        assert_eq!(sh_quote("it's"), "'it'\"'\"'s'");
    }
}
