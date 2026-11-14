//! Single-instance data-root lock (`runtime/lock.ts` parity).
//!
//! The lock is an exclusively created JSON file holding the owner pid and token.
//! A stale file (holder pid gone) is quarantined with a rename before retrying,
//! and release only removes the file when the token still matches.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::layout::{now_ms, random_hex, random_uuid};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockInspection {
    Missing,
    Active { pid: u32 },
    Stale { pid: u32 },
    Invalid,
    Unreadable { error: String },
}

#[derive(Debug)]
pub struct DataRootLock {
    path: PathBuf,
    owner_token: std::sync::Mutex<Option<String>>,
}

#[derive(Debug)]
struct Owner {
    pid: Option<u32>,
    owner_token: Option<String>,
}

impl DataRootLock {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            owner_token: std::sync::Mutex::new(None),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub async fn inspect(&self) -> LockInspection {
        match tokio::fs::read_to_string(&self.path).await {
            Ok(raw) => match parse_owner(&raw) {
                Some(owner) => match owner.pid {
                    Some(pid) if holder_alive(pid) => LockInspection::Active { pid },
                    Some(pid) => LockInspection::Stale { pid },
                    None => LockInspection::Invalid,
                },
                None => LockInspection::Invalid,
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => LockInspection::Missing,
            Err(error) => LockInspection::Unreadable {
                error: error.to_string(),
            },
        }
    }

    pub async fn acquire(&self) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        for attempt in 0..100 {
            if self.try_acquire_once().await? {
                return Ok(());
            }
            match tokio::fs::read_to_string(&self.path).await {
                Ok(raw) => {
                    if let Some(owner) = parse_owner(&raw) {
                        if owner.pid.is_some_and(holder_alive) {
                            return Err(std::io::Error::other(
                                "Another ZCode Server instance is already running",
                            ));
                        }
                    }
                    self.claim_stale(&raw).await;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            if attempt > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        }
        Err(std::io::Error::other(
            "Another ZCode Server instance is already running",
        ))
    }

    pub async fn release(&self) {
        let Some(token) = self
            .owner_token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
        else {
            return;
        };

        self.release_owned(&token).await;
    }

    async fn try_acquire_once(&self) -> std::io::Result<bool> {
        let owner_token = random_uuid();
        let mut options = tokio::fs::OpenOptions::new();
        options.write(true).create_new(true);
        let mut file = match options.open(&self.path).await {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
            Err(error) => return Err(error),
        };
        use tokio::io::AsyncWriteExt;
        let record = json!({
            "pid": std::process::id(),
            "acquiredAt": now_ms(),
            "ownerToken": owner_token.clone(),
        });
        file.write_all(format!("{record}\n").as_bytes()).await?;
        file.flush().await?;
        *self
            .owner_token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(owner_token);
        Ok(true)
    }

    async fn read_owner(&self) -> Option<Owner> {
        let raw = tokio::fs::read_to_string(&self.path).await.ok()?;
        parse_owner(&raw)
    }

    async fn claim_stale(&self, expected_raw: &str) {
        let quarantine = self.path.with_file_name(format!(
            "server.lock.stale-{}-{}",
            std::process::id(),
            random_hex(6)
        ));
        if tokio::fs::rename(&self.path, &quarantine).await.is_err() {
            return;
        }
        let claimed = tokio::fs::read_to_string(&quarantine).await.ok();
        if claimed.as_deref() == Some(expected_raw) {
            let _ = tokio::fs::remove_file(&quarantine).await;
        } else {
            // A newer owner appeared between inspection and claim: put it back.
            let _ = tokio::fs::rename(&quarantine, &self.path).await;
        }
    }

    async fn release_owned(&self, token: &str) {
        let Some(owner) = self.read_owner().await else {
            return;
        };
        if owner.owner_token.as_deref() != Some(token) {
            return;
        }
        let quarantine = self.path.with_file_name(format!(
            "server.lock.release-{}-{}",
            std::process::id(),
            random_hex(6)
        ));
        if tokio::fs::rename(&self.path, &quarantine).await.is_err() {
            return;
        }
        let claimed = tokio::fs::read_to_string(&quarantine).await.ok();
        if claimed.is_some() {
            let _ = tokio::fs::remove_file(&quarantine).await;
        }
    }
}

fn holder_alive(pid: u32) -> bool {
    pid == std::process::id() || nc_code_proc::pid_alive(pid)
}

fn parse_owner(raw: &str) -> Option<Owner> {
    let value: Value = serde_json::from_str(raw).ok()?;
    Some(Owner {
        pid: value
            .get("pid")
            .and_then(Value::as_u64)
            .and_then(|pid| u32::try_from(pid).ok())
            .filter(|pid| *pid > 0),
        owner_token: value
            .get("ownerToken")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lock_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "nc-cli-lock-{}-{tag}-{}",
            std::process::id(),
            random_hex(6)
        ))
    }

    #[tokio::test]
    async fn acquire_inspect_and_release() {
        let path = lock_path("roundtrip");
        let lock = DataRootLock::new(&path);
        assert_eq!(lock.inspect().await, LockInspection::Missing);
        lock.acquire().await.expect("acquire");
        assert_eq!(
            lock.inspect().await,
            LockInspection::Active {
                pid: std::process::id()
            }
        );
        lock.release().await;
        assert_eq!(lock.inspect().await, LockInspection::Missing);
    }

    #[tokio::test]
    async fn a_second_live_holder_is_rejected() {
        let path = lock_path("held");
        let first = DataRootLock::new(&path);
        first.acquire().await.expect("acquire");
        let second = DataRootLock::new(&path);
        let error = second.acquire().await.expect_err("must reject");
        assert!(error.to_string().contains("already running"), "{error}");
        first.release().await;
    }

    #[tokio::test]
    async fn a_stale_lock_is_reclaimed() {
        let path = lock_path("stale");
        // pid 0 is invalid, so this is an invalid lock; write a very unlikely pid
        // and rely on pid_alive reporting it absent.
        tokio::fs::write(
            &path,
            json!({"pid": 4_000_000_000u64, "ownerToken": "x"}).to_string(),
        )
        .await
        .expect("write");
        let lock = DataRootLock::new(&path);
        lock.acquire().await.expect("reclaim stale");
        assert_eq!(
            lock.inspect().await,
            LockInspection::Active {
                pid: std::process::id()
            }
        );
        lock.release().await;
    }

    #[tokio::test]
    async fn corrupt_lock_is_reported_invalid_and_reclaimed() {
        let path = lock_path("corrupt");
        tokio::fs::write(&path, "{not json").await.expect("write");
        let lock = DataRootLock::new(&path);
        assert_eq!(lock.inspect().await, LockInspection::Invalid);
        lock.acquire().await.expect("reclaim invalid");
        lock.release().await;
    }
}
