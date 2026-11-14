//! `nc-code-server` Ã¥ÂÂ¯Ã¦â€°Â§Ã¨Â¡Å’Ã¥â€¦Â¥Ã¥ÂÂ£Ã¯Â¼Å¡Ã¨Â§Â£Ã¦Å¾Â CLIÃ£â‚¬ÂÃ§Â»â€˜Ã¥Â®Å¡ TCPÃ£â‚¬ÂÃ¦â€°â€œÃ¥ÂÂ° `LISTENING <addr>` Ã¤Â¾â€º e2e Ã¨Â§Â£Ã¦Å¾ÂÃ£â‚¬â€š

use std::path::PathBuf;

use clap::Parser;
use nc_code_server::{serve_with_shutdown, ServerOptions, WorkspaceInfo};
use nc_code_service_core::AppPaths;
use tokio::net::TcpListener;

/// ZCode axum serverÃ¯Â¼Ë†S5Ã¯Â¼â€°Ã¯Â¼Å¡Ã©Ââ„¢Ã¦â‚¬Â UI + Ã¥ÂÂ¥Ã¥ÂºÂ·Ã¦Å½Â¢Ã¦Âµâ€¹ + Ã©â‚¬Å¡Ã©Ââ€œ RPC + NC-AGÃ£â‚¬â€š
#[derive(Parser, Debug)]
#[command(name = "zcode-server", about = "ZCode axum server (S5)")]
struct Args {
    /// Ã§â€ºâ€˜Ã¥ÂÂ¬Ã¥Å“Â°Ã¥Ââ‚¬
    #[arg(long, default_value = "127.0.0.1")]
    host: String,

    /// Ã§â€ºâ€˜Ã¥ÂÂ¬Ã§Â«Â¯Ã¥ÂÂ£Ã¯Â¼Ë†0 = Ã§â€Â±Ã§Â³Â»Ã§Â»Å¸Ã¥Ë†â€ Ã©â€¦ÂÃ¯Â¼Å’Ã¥Â®Å¾Ã©â„¢â€¦Ã¥Å“Â°Ã¥Ââ‚¬Ã¦â€°â€œÃ¥ÂÂ°Ã¥Ë†Â° stdoutÃ¯Â¼â€°
    #[arg(long, default_value_t = 0)]
    port: u16,

    /// Ã©Ââ„¢Ã¦â‚¬ÂÃ¨Âµâ€žÃ¦ÂºÂÃ§â€ºÂ®Ã¥Â½â€¢Ã¯Â¼Ë†Ã¦Å“ÂªÃ¥â€˜Â½Ã¤Â¸Â­Ã¦â€“â€¡Ã¤Â»Â¶Ã¦â€”Â¶ SPA fallback Ã¥Ë†Â° index.htmlÃ¯Â¼â€°
    #[arg(long)]
    static_dir: Option<PathBuf>,

    /// Ã¥Ë†ÂÃ¥Â§â€¹Ã¥Â·Â¥Ã¤Â½Å“Ã¥Å’ÂºÃ¯Â¼Ë†Ã¥Â¹Â¿Ã¥â€˜Å Ã§Â»â„¢ /api/server-infoÃ¯Â¼â€ºÃ©Â»ËœÃ¨Â®Â¤Ã¥Â½â€œÃ¥â€°ÂÃ§â€ºÂ®Ã¥Â½â€¢Ã¯Â¼â€°
    #[arg(long)]
    workspace: Option<PathBuf>,

    /// Ã¦â€¢Â°Ã¦ÂÂ®Ã¦Â Â¹Ã§â€ºÂ®Ã¥Â½â€¢Ã¯Â¼Ë†Ã©Â»ËœÃ¨Â®Â¤ AppPaths Ã§Å¡â€ž homeÃ¯Â¼â€°
    #[arg(long)]
    data_dir: Option<PathBuf>,

    /// SPA fallback (unknown non-API GET serves index.html). Defaults to true;
    /// `scripts/prod-web.mjs` passes `--spa-fallback true`.
    #[arg(long)]
    spa_fallback: Option<bool>,

    /// Require this token on `/api/*` and `/ws*` (Bearer header, `?token=`,
    /// `x-zcode-token`, or the `zcode_lite_token` cookie). The env
    /// `ZCODE_SERVER_AUTH_TOKEN` is used when the flag is absent.
    #[arg(long)]
    token: Option<String>,

    /// Serve the channel protocol over stdin/stdout instead of TCP. Used by the
    /// remote host supervisor (`wsl.exe` / `docker exec`) as the TS
    /// `stdio-socket` equivalent. stdout carries protocol frames only.
    #[arg(long)]
    stdio: bool,

    /// Exit when stdin reaches EOF. The standalone CLI supervisor spawns the
    /// server with a private stdin pipe and sets this flag, so a crashed or
    /// SIGKILLed supervisor cannot leave an orphan holding the data-root lock
    /// (TS `parentDisconnect.ts`).
    #[arg(long)]
    exit_on_stdin_close: bool,
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let args = Args::parse();
    let workspace = args
        .workspace
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let mut paths = AppPaths::from_env();
    if let Some(data_dir) = args.data_dir.clone() {
        paths = paths.with_data_base_dir(data_dir);
    }
    let backend = nc_code_app::build(paths)
        .map_err(|error| std::io::Error::other(format!("channel registration failed: {error}")))?;

    if args.stdio {
        // Remote host mode (WSL/Docker/SSH supervisor spawns this child and runs
        // the channel protocol over its stdio). No listener, no NC-AG routes.
        eprintln!("[zcode-server] stdio host ready");
        return nc_code_server::stdio::serve_stdio(
            backend.registry,
            nc_code_channels::ClientMode::DesktopContinuous,
            nc_code_server::ws::next_connection_id("stdio"),
        )
        .await;
    }

    // NC-AG orchestration runtime (specs/nc-ag-orchestration.md): its routes mount on
    // the same router; a config error fails startup rather than silently serving 404.
    let ncag_config =
        nc_code_orchestrator::NcagConfig::from_env().map_err(std::io::Error::other)?;
    let ncag_paths = AppPaths::from_env();
    let ncag = nc_code_orchestrator::main_support::runtime_from_config(ncag_config, &ncag_paths)
        .map_err(|error| {
            std::io::Error::other(format!("NC-AG startup failed: {}", error.message))
        })?;
    let _ncag_shutdown = ncag.spawn_background();

    let auth_token = args
        .token
        .clone()
        .or_else(|| std::env::var("ZCODE_SERVER_AUTH_TOKEN").ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    struct AgentTaskActivity(std::sync::Arc<nc_code_services_agent::AgentService>);
    #[async_trait::async_trait]
    impl nc_code_server::TaskActivity for AgentTaskActivity {
        async fn running_task_count(&self) -> usize {
            self.0.running_task_count().await
        }
    }
    let options = ServerOptions {
        static_dir: args.static_dir,
        spa_fallback: args.spa_fallback.unwrap_or(true),
        server_id: resolve_server_id(std::env::var_os("ZCODE_SERVER_ROOT").map(PathBuf::from))
            .map_err(|error| {
                std::io::Error::other(format!("server identity unavailable: {error}"))
            })?,
        name: None,
        auth_token,
        workspaces: vec![WorkspaceInfo::new(workspace.to_string_lossy().to_string())],
        remote: Some(std::sync::Arc::clone(&backend.client.remotes)),
        ncag: Some(std::sync::Arc::new(ncag)),
        task_activity: Some(std::sync::Arc::new(AgentTaskActivity(
            std::sync::Arc::clone(&backend.agent.service),
        ))),
    };

    let listener = TcpListener::bind((args.host.as_str(), args.port)).await?;
    let addr = listener.local_addr()?;
    // e2e depends on this exact line to learn the bound address (--port 0).
    println!("LISTENING {addr}");
    serve_with_shutdown(
        listener,
        backend.registry,
        options,
        shutdown_signal(args.exit_on_stdin_close),
    )
    .await?;
    Ok(())
}

/// Installed-server identity: the supervisor passes `ZCODE_SERVER_ROOT`, and
/// the install marker's `installationId` is the stable
/// `/api/server-info.serverId` (TS `serverIdentity.ts` +
/// `installationOwnership.ts`). A missing/invalid marker fails startup (fail
/// closed) instead of silently minting a second identity. Without the env, the
/// hostname is used with the TS fallback.
fn resolve_server_id(server_root: Option<PathBuf>) -> std::io::Result<String> {
    let Some(root) = server_root.filter(|root| !root.as_os_str().is_empty()) else {
        return Ok(hostname_fallback());
    };
    let install_path = root.join("install.json");
    let text = std::fs::read_to_string(&install_path).map_err(|error| {
        std::io::Error::other(format!(
            "ZCode Server ownership marker is missing or invalid: {} ({error})",
            install_path.display()
        ))
    })?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|error| {
        std::io::Error::other(format!(
            "ZCode Server ownership marker is invalid: {} ({error})",
            install_path.display()
        ))
    })?;
    let valid_product =
        value.get("product").and_then(serde_json::Value::as_str) == Some("zcode-server");
    let valid_schema = value
        .get("schemaVersion")
        .and_then(serde_json::Value::as_u64)
        == Some(1);
    let installation_id = value
        .get("installationId")
        .and_then(serde_json::Value::as_str)
        .filter(|id| is_uuid(id))
        .map(str::to_string);
    let canonical = value
        .get("canonicalServerRoot")
        .and_then(serde_json::Value::as_str)
        .filter(|path| !path.is_empty())
        .map(str::to_string);
    let (Some(installation_id), Some(canonical)) = (installation_id, canonical) else {
        return Err(std::io::Error::other(format!(
            "ZCode Server ownership marker is invalid: {}",
            install_path.display()
        )));
    };
    if !valid_product || !valid_schema {
        return Err(std::io::Error::other(format!(
            "ZCode Server ownership marker is invalid: {}",
            install_path.display()
        )));
    }
    let expected = std::fs::canonicalize(&canonical).map_err(|error| {
        std::io::Error::other(format!(
            "ZCode Server ownership root cannot be resolved: {canonical} ({error})"
        ))
    })?;
    let actual = std::fs::canonicalize(&root).map_err(|error| {
        std::io::Error::other(format!(
            "ZCode Server ownership root cannot be resolved: {} ({error})",
            root.display()
        ))
    })?;
    if expected != actual {
        return Err(std::io::Error::other(format!(
            "ZCode Server ownership root mismatch: expected {}, received {}",
            expected.display(),
            actual.display()
        )));
    }
    Ok(installation_id)
}

fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (index, byte) in bytes.iter().enumerate() {
        match index {
            8 | 13 | 18 | 23 => {
                if *byte != b'-' {
                    return false;
                }
            }
            _ => {
                if !byte.is_ascii_hexdigit() {
                    return false;
                }
            }
        }
    }
    true
}

fn hostname_fallback() -> String {
    for key in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(value) = std::env::var(key) {
            let value = value.trim();
            if !value.is_empty() {
                return value.to_string();
            }
        }
    }
    "zcode-server".to_string()
}

/// Ctrl-C / SIGTERM, plus (when requested) the supervisor's stdin pipe closing.
async fn shutdown_signal(exit_on_stdin_close: bool) {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut stream) => {
                let _ = stream.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    let stdin_close = async {
        if !exit_on_stdin_close {
            std::future::pending::<()>().await;
            return;
        }
        use tokio::io::AsyncReadExt;
        let mut stdin = tokio::io::stdin();
        let mut buffer = [0u8; 1024];
        loop {
            match stdin.read(&mut buffer).await {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    // Stray supervisor input is not a command.
                }
            }
        }
    };

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
        _ = stdin_close => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "nc-server-id-{}-{tag}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&root).expect("temp root");
        root
    }

    fn write_marker(root: &Path, id: &str, canonical: &Path) {
        let marker = serde_json::json!({
            "product": "zcode-server",
            "schemaVersion": 1,
            "canonicalServerRoot": canonical.to_string_lossy(),
            "installationId": id,
            "installedAt": 1,
        });
        std::fs::write(root.join("install.json"), marker.to_string()).expect("marker");
    }

    #[test]
    fn server_id_comes_from_the_install_marker() {
        let root = temp_root("valid");
        let canonical = std::fs::canonicalize(&root).expect("canonical");
        let id = "3f8a6c1e-2b4d-4f6a-9c0e-1d2b3a4c5d6e";
        write_marker(&root, id, &canonical);
        assert_eq!(resolve_server_id(Some(root.clone())).expect("id"), id);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn missing_or_invalid_marker_fails_closed() {
        let root = temp_root("missing");
        let error = resolve_server_id(Some(root.clone())).expect_err("must fail");
        assert!(error.to_string().contains("ownership marker"), "{error}");
        std::fs::write(root.join("install.json"), "{not json").expect("write");
        let error = resolve_server_id(Some(root.clone())).expect_err("must fail");
        assert!(error.to_string().contains("invalid"), "{error}");
        let canonical = std::fs::canonicalize(&root).expect("canonical");
        write_marker(&root, "not-a-uuid", &canonical);
        let error = resolve_server_id(Some(root.clone())).expect_err("must fail");
        assert!(error.to_string().contains("invalid"), "{error}");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn marker_for_another_root_is_rejected() {
        let root = temp_root("mismatch");
        let other = temp_root("other");
        write_marker(
            &root,
            "3f8a6c1e-2b4d-4f6a-9c0e-1d2b3a4c5d6e",
            &std::fs::canonicalize(&other).expect("canonical"),
        );
        let error = resolve_server_id(Some(root.clone())).expect_err("must fail");
        assert!(error.to_string().contains("mismatch"), "{error}");
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(other);
    }

    #[test]
    fn without_a_server_root_the_hostname_is_used() {
        let id = resolve_server_id(None).expect("hostname");
        assert!(!id.trim().is_empty());
        assert_eq!(id, hostname_fallback());
    }
}
