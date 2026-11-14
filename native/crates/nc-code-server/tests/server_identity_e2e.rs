//! Integration proof for the two `server-core` behaviors the TS core had and the
//! Rust server must keep:
//!
//! 1. `serverId` in `/api/server-info` is the install marker's `installationId`
//!    when the supervisor passes `ZCODE_SERVER_ROOT` (TS `serverIdentity.ts`).
//! 2. `--exit-on-stdin-close` makes the server exit when the supervisor's stdin
//!    pipe closes, so a killed supervisor cannot leave an orphan holding the
//!    data-root lock (TS `parentDisconnect.ts`).
//!
//! The test drives the real binary, not a handler.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const INSTALLATION_ID: &str = "3f8a6c1e-2b4d-4f6a-9c0e-1d2b3a4c5d6e";

struct KillOnDrop(Option<Child>);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "nc-server-e2e-{}-{tag}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(root.join("server")).expect("server root");
    std::fs::create_dir_all(root.join("workspace")).expect("workspace");
    std::fs::create_dir_all(root.join("data")).expect("data");
    root
}

fn http_get(addr: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )
    .expect("request");
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("response");
    let (_, body) = response
        .split_once("\r\n\r\n")
        .expect("HTTP response has headers");
    body.to_string()
}

fn body_json(body: &str) -> serde_json::Value {
    // `Connection: close` still uses content-length; tolerate trailing bytes.
    let start = body.find('{').expect("JSON body");
    serde_json::from_str(&body[start..]).expect("valid JSON body")
}

#[test]
fn server_id_is_the_install_marker_and_stdin_close_exits() {
    let root = temp_root("identity");
    let server_root = root.join("server");
    let canonical = std::fs::canonicalize(&server_root).expect("canonical root");
    let marker = serde_json::json!({
        "product": "zcode-server",
        "schemaVersion": 1,
        "canonicalServerRoot": canonical.to_string_lossy(),
        "installationId": INSTALLATION_ID,
        "installedAt": 1,
    });
    std::fs::write(server_root.join("install.json"), marker.to_string()).expect("marker");

    let child = Command::new(env!("CARGO_BIN_EXE_zcode-server"))
        .arg("--host")
        .arg("127.0.0.1")
        .arg("--port")
        .arg("0")
        .arg("--workspace")
        .arg(root.join("workspace"))
        .arg("--data-dir")
        .arg(root.join("data"))
        .arg("--exit-on-stdin-close")
        .env("ZCODE_SERVER_ROOT", &server_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn zcode-server");
    let mut guard = KillOnDrop(Some(child));

    let stdout = guard
        .0
        .as_mut()
        .expect("child")
        .stdout
        .take()
        .expect("stdout");
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if line.starts_with("LISTENING ") {
                let _ = tx.send(line);
                break;
            }
        }
    });
    let listening = rx
        .recv_timeout(Duration::from_secs(60))
        .expect("server must print LISTENING");
    let addr = listening
        .trim()
        .strip_prefix("LISTENING ")
        .expect("LISTENING prefix")
        .to_string();

    let info = body_json(&http_get(&addr, "/api/server-info"));
    assert_eq!(
        info["serverId"], INSTALLATION_ID,
        "serverId must be the installation id: {info:?}"
    );
    assert_eq!(info["protocolVersion"], 1);

    // Dropping the write half of the pipe must look like supervisor death.
    drop(guard.0.as_mut().expect("child").stdin.take());
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut exited = false;
    while Instant::now() < deadline {
        if let Some(status) = guard.0.as_mut().expect("child").try_wait().expect("wait") {
            assert!(status.success(), "expected a clean exit, got {status:?}");
            exited = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        exited,
        "server must exit when the supervisor stdin pipe closes"
    );

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn missing_install_marker_fails_startup_when_a_server_root_is_given() {
    let root = temp_root("no-marker");
    let server_root = root.join("server");
    let output = Command::new(env!("CARGO_BIN_EXE_zcode-server"))
        .arg("--host")
        .arg("127.0.0.1")
        .arg("--port")
        .arg("0")
        .arg("--workspace")
        .arg(root.join("workspace"))
        .arg("--data-dir")
        .arg(root.join("data"))
        .env("ZCODE_SERVER_ROOT", &server_root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("run zcode-server");
    assert!(!output.status.success(), "startup must fail closed");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("ownership marker"),
        "unexpected stderr: {stderr}"
    );
    let _ = std::fs::remove_dir_all(root);
}
