//! Shared harness for native integration tests.
//!
//! Spec: `specs/native-test-architecture.md`.
//!
//! The crate is intentionally dependency-free: it uses only `std`, so adding it
//! as a dev-dependency does not change the production dependency graph.

use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

static WORKSPACE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A unique temporary directory that removes itself on drop.
pub struct TestWorkspace {
    path: PathBuf,
}

impl TestWorkspace {
    pub fn new(label: &str) -> io::Result<Self> {
        let unique = format!(
            "{}-{}-{}",
            sanitize(label),
            std::process::id(),
            WORKSPACE_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join("nc-code-testkit").join(unique);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn join(&self, child: impl AsRef<Path>) -> PathBuf {
        self.path.join(child)
    }
}

impl Drop for TestWorkspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn sanitize(label: &str) -> String {
    label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// A child process that is killed and reaped on drop.
pub struct ChildGuard {
    child: Child,
}

impl ChildGuard {
    pub fn new(child: Child) -> Self {
        Self { child }
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn kill(&mut self) -> io::Result<()> {
        self.child.kill()
    }

    pub fn wait(&mut self) -> io::Result<std::process::ExitStatus> {
        self.child.wait()
    }

    pub fn try_wait(&mut self) -> io::Result<Option<std::process::ExitStatus>> {
        self.child.try_wait()
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A spawned server whose readiness line has been observed.
pub struct SpawnedServer {
    pub child: ChildGuard,
    pub ready_line: String,
    pub ready_value: String,
}

/// Spawn a process and wait until `ready` returns `Some(value)` for a stdout
/// line. Stderr is inherited so startup failures remain visible. The child is
/// killed and reaped if the timeout expires or the process exits first.
pub fn spawn_and_wait<P, I, S, F>(
    program: P,
    args: I,
    mut ready: F,
    timeout: Duration,
) -> io::Result<SpawnedServer>
where
    P: AsRef<OsStr>,
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
    F: FnMut(&str) -> Option<String>,
{
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("child stdout was not piped"))?;
    let (tx, rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });

    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "server readiness timeout",
            ));
        }

        match rx.recv_timeout(remaining) {
            Ok(line) => {
                if let Some(value) = ready(&line) {
                    return Ok(SpawnedServer {
                        child: ChildGuard::new(child),
                        ready_line: line,
                        ready_value: value,
                    });
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "server readiness timeout",
                ));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let status = child.wait()?;
                return Err(io::Error::other(format!(
                    "server exited before readiness: {status}"
                )));
            }
        }
    }
}

/// Poll `predicate` until it succeeds or `timeout` expires.
pub fn wait_until<F>(timeout: Duration, mut predicate: F) -> bool
where
    F: FnMut() -> bool,
{
    let deadline = Instant::now() + timeout;
    loop {
        if predicate() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(25));
    }
}

/// Assert that `condition` becomes true within `timeout`.
#[macro_export]
macro_rules! assert_eventually {
    ($timeout:expr, $condition:expr $(,)?) => {{
        assert!(
            $crate::wait_until($timeout, || $condition),
            "condition not met within {:?}: {}",
            $timeout,
            stringify!($condition)
        );
    }};
    ($timeout:expr, $condition:expr, $($arg:tt)+) => {{
        assert!($crate::wait_until($timeout, || $condition), $($arg)+);
    }};
}

/// Bind an ephemeral loopback port and return it. The listener is dropped before
/// returning, so the port can be raced by another process; use it only for
/// tests that retry or that pass `--port 0` where possible.
pub fn free_port() -> io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    Ok(listener.local_addr()?.port())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_cleanup_removes_directory() {
        let path = {
            let workspace = TestWorkspace::new("cleanup").unwrap();
            let file = workspace.join("file.txt");
            std::fs::write(&file, b"x").unwrap();
            assert!(file.exists());
            workspace.path().to_path_buf()
        };
        assert!(!path.exists());
    }

    #[test]
    fn wait_until_observes_late_condition() {
        let start = Instant::now();
        assert!(wait_until(Duration::from_secs(2), || {
            start.elapsed() >= Duration::from_millis(50)
        }));
        assert!(!wait_until(Duration::from_millis(50), || false));
    }

    #[test]
    fn assert_eventually_macro_accepts_late_condition() {
        let start = Instant::now();
        assert_eventually!(
            Duration::from_secs(1),
            start.elapsed() >= Duration::from_millis(10)
        );
    }

    #[test]
    fn free_port_is_bindable() {
        let port = free_port().unwrap();
        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        assert_eq!(listener.local_addr().unwrap().port(), port);
    }

    #[cfg(windows)]
    #[test]
    fn spawn_and_wait_reads_ready_line() {
        let server = spawn_and_wait(
            "cmd",
            ["/C", "echo READY 127.0.0.1:4242"],
            |line| line.strip_prefix("READY ").map(str::to_owned),
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(server.ready_value, "127.0.0.1:4242");
    }

    #[cfg(unix)]
    #[test]
    fn spawn_and_wait_reads_ready_line() {
        let server = spawn_and_wait(
            "sh",
            ["-c", "echo READY 127.0.0.1:4242"],
            |line| line.strip_prefix("READY ").map(str::to_owned),
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(server.ready_value, "127.0.0.1:4242");
    }
}
