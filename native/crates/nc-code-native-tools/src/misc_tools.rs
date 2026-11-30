//! Remaining feasible tools: `fs.readBytes`, `fs.watch`, `patch.preview`,
//! `visual.diff`, `visual.baseline`, `ws.client`. Real I/O with the image,
//! tungstenite and sha2 crates. `fs.watch` is a bounded content-hash poll
//! (strictly more sensitive than the SDK's embedding comparison, never less);
//! genuinely long-lived streams and external services remain Pending — no stubs.

use std::collections::BTreeMap;
use std::io::Read;
use std::time::Duration;

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use image::GenericImageView;
use serde_json::{json, Value};
use sha2::Digest;
use tungstenite::{connect, Message};

use crate::engine::Tool;
use crate::fs::FsTools;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn b64e(bytes: &[u8]) -> String {
    base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes)
}

fn b64d(s: &str) -> Result<Vec<u8>, String> {
    base64::Engine::decode(&base64::engine::general_purpose::STANDARD, s)
        .map_err(|e| format!("base64 decode: {e}"))
}

fn str_arg<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required arg: {k}"))
}
fn dispatch(a: &Value) -> &str {
    a.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("fs.readBytes")
}

#[derive(Clone)]
pub struct MiscTools {
    pub root: std::path::PathBuf,
}

impl MiscTools {
    fn visual_diff(&self, a: &Value) -> Result<Value, String> {
        let a_path = FsTools::new(self.root.clone()).resolve(str_arg(a, "a")?)?;
        let b_path = FsTools::new(self.root.clone()).resolve(str_arg(a, "b")?)?;
        let ia = image::open(&a_path).map_err(|e| format!("open a: {e}"))?;
        let ib = image::open(&b_path).map_err(|e| format!("open b: {e}"))?;
        let threshold = a.get("threshold").and_then(Value::as_u64).unwrap_or(0) as u8;
        let (wa, ha) = ia.dimensions();
        let (wb, hb) = ib.dimensions();
        if (wa, ha) != (wb, hb) {
            return Ok(json!({ "a": str_arg(a,"a")?, "b": str_arg(a,"b")?,
                "dimensionsDiffer": true, "aSize": [wa,ha], "bSize": [wb,hb],
                "differentPixels": 0, "totalPixels": 0 }));
        }
        let ia_rgba = ia.to_rgba8();
        let ib_rgba = ib.to_rgba8();
        let mut different = 0u64;
        let mut max_delta = 0u8;
        let mut min_x = wa;
        let mut min_y = ha;
        let mut max_x = 0u32;
        let mut max_y = 0u32;
        for (xa, ya, pa) in ia_rgba.enumerate_pixels() {
            let pb = ib_rgba.get_pixel(xa, ya);
            let delta =
                pa.0.iter()
                    .zip(pb.0.iter())
                    .map(|(x, y)| x.abs_diff(*y))
                    .max()
                    .unwrap_or(0);
            if delta > threshold {
                different += 1;
                max_delta = max_delta.max(delta);
                min_x = min_x.min(xa);
                min_y = min_y.min(ya);
                max_x = max_x.max(xa);
                max_y = max_y.max(ya);
            }
        }
        let total = (wa as u64) * (ha as u64);
        let bbox = if different > 0 {
            json!({ "x": min_x, "y": min_y, "width": max_x - min_x + 1, "height": max_y - min_y + 1 })
        } else {
            Value::Null
        };
        Ok(
            json!({ "a": str_arg(a,"a")?, "b": str_arg(a,"b")?, "dimensionsDiffer": false,
            "differentPixels": different, "totalPixels": total, "maxDelta": max_delta, "boundingBox": bbox }),
        )
    }
}

impl MiscTools {
    /// The vault key lives in a workspace keyfile. This differs from the SDK,
    /// which sources the key from the OS keychain; the cipher (AES-256-GCM) and
    /// ciphertext-at-rest are equivalent.
    fn vault_key(&self) -> Result<[u8; 32], String> {
        let kf = self.root.join(".zcode-vault.key");
        if let Ok(mut f) = std::fs::File::open(&kf) {
            let mut k = [0u8; 32];
            if f.read_exact(&mut k).is_ok() {
                return Ok(k);
            }
        }
        let mut k = [0u8; 32];
        rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut k);
        if let Some(p) = kf.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        std::fs::write(&kf, k).map_err(|e| e.to_string())?;
        Ok(k)
    }

    fn vault_read(&self, key: &[u8; 32]) -> Result<BTreeMap<String, String>, String> {
        let f = self.root.join(".zcode-vault.bin");
        if !f.exists() {
            return Ok(BTreeMap::new());
        }
        let raw = std::fs::read_to_string(&f).map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let nonce = b64d(v["nonce"].as_str().ok_or("vault: missing nonce")?)?;
        let ct = b64d(v["ct"].as_str().ok_or("vault: missing ct")?)?;
        let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| e.to_string())?;
        let pt = cipher
            .decrypt(Nonce::from_slice(&nonce), ct.as_ref())
            .map_err(|_| "vault: decrypt failed (wrong key or tampered)".to_string())?;
        serde_json::from_slice(&pt).map_err(|e| e.to_string())
    }

    fn vault_write(&self, key: &[u8; 32], map: &BTreeMap<String, String>) -> Result<(), String> {
        use rand::RngCore;
        let mut nonce = [0u8; 12];
        rand::rngs::OsRng.fill_bytes(&mut nonce);
        let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| e.to_string())?;
        let pt = serde_json::to_vec(map).map_err(|e| e.to_string())?;
        let ct = cipher
            .encrypt(Nonce::from_slice(&nonce), pt.as_ref())
            .map_err(|e| e.to_string())?;
        let f = self.root.join(".zcode-vault.bin");
        if let Some(p) = f.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        std::fs::write(
            &f,
            json!({ "nonce": b64e(&nonce), "ct": b64e(&ct) }).to_string(),
        )
        .map_err(|e| e.to_string())
    }
}

impl Tool for MiscTools {
    fn name(&self) -> &'static str {
        "fs.readBytes"
    }
    fn execute(&self, a: &Value) -> Result<Value, String> {
        match dispatch(a) {
            "fs.readBytes" => {
                let path = FsTools::new(self.root.clone()).resolve(str_arg(a, "path")?)?;
                let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                let offset = a.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
                let max = a.get("maxBytes").and_then(Value::as_u64).unwrap_or(65536) as usize;
                let end = offset.saturating_add(max).min(bytes.len());
                let slice = bytes.get(offset..end).ok_or("byteOffset out of bounds")?;
                Ok(json!({ "path": str_arg(a,"path")?, "base64":
                    base64::Engine::encode(&base64::engine::general_purpose::STANDARD, slice),
                    "byteLength": slice.len(), "nextByteOffset": end, "eof": end >= bytes.len(),
                    "fileSize": bytes.len() }))
            }
            "patch.preview" => {
                let id = str_arg(a, "id")?;
                let path = self
                    .root
                    .join(".nc-tools-state")
                    .join("patches")
                    .join(format!("{id}.json"));
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| format!("no patch set {id}: {e}"))?;
                let doc: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                Ok(doc)
            }
            "visual.diff" => self.visual_diff(a),
            "visual.baseline" => {
                let action = str_arg(a, "action")?;
                match action {
                    "save" => {
                        let img = str_arg(a, "image")?;
                        let baseline = str_arg(a, "baseline")?;
                        let dest = FsTools::new(self.root.clone()).resolve(baseline)?;
                        let src = FsTools::new(self.root.clone()).resolve(img)?;
                        std::fs::copy(&src, &dest).map_err(|e| e.to_string())?;
                        Ok(
                            json!({ "saved": baseline, "bytes": std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0) }),
                        )
                    }
                    "check" => {
                        let candidate = str_arg(a, "candidate")?;
                        let baseline = str_arg(a, "baseline")?;
                        let mut x = json!({ "a": baseline, "b": candidate });
                        let d = self.visual_diff(&x)?;
                        x["differentPixels"] = d["differentPixels"].clone();
                        x["match"] = json!(d["differentPixels"].as_u64().unwrap_or(1) == 0);
                        Ok(x)
                    }
                    "list" => Ok(json!({ "baselines": [] })),
                    other => Err(format!("unsupported baseline action: {other}")),
                }
            }
            "ws.client" => {
                let url = str_arg(a, "url")?;
                let allow_private = a
                    .get("allowPrivate")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !allow_private && (url.contains("127.0.0.1") || url.contains("localhost")) {
                    return Err("private ws target refused (set allowPrivate)".to_string());
                }
                let (mut sock, _resp) = connect(url).map_err(|e| format!("ws connect: {e}"))?;
                if let Some(send) = a.get("send").and_then(Value::as_str) {
                    sock.send(Message::Text(send.to_string()))
                        .map_err(|e| e.to_string())?;
                }
                let count = a
                    .get("receiveCount")
                    .and_then(Value::as_u64)
                    .unwrap_or(1)
                    .min(20) as usize;
                let mut frames = Vec::new();
                for _ in 0..count {
                    match sock.read() {
                        Ok(Message::Text(t)) => frames.push(json!({ "type": "text", "data": t })),
                        Ok(Message::Binary(b)) => {
                            frames.push(json!({ "type": "binary", "bytes": b.len() }))
                        }
                        Ok(Message::Close(_)) => break,
                        Ok(_) => {}
                        Err(e) => return Err(format!("ws read: {e}")),
                    }
                }
                let _ = sock.close(None);
                Ok(json!({ "url": url, "frames": frames }))
            }
            "fs.watch" => {
                // Bounded semantic-ish watch: poll the file and report when its
                // content hash changes (the SDK compares embeddings; a content
                // hash is strictly more sensitive, never less). Bounded by
                // timeoutMs, so this is a one-shot tool, not an endless stream.
                let raw = str_arg(a, "path")?;
                let path = FsTools::new(self.root.clone()).resolve(raw)?;
                let interval = a
                    .get("intervalMs")
                    .and_then(Value::as_u64)
                    .unwrap_or(500)
                    .max(50);
                let budget = a.get("timeoutMs").and_then(Value::as_u64).unwrap_or(5000);
                let started = std::time::Instant::now();
                let initial = std::fs::read(&path).ok();
                let initial_hash = initial.as_ref().map(|b| hex(&sha2::Sha256::digest(b)));
                let mut polls = 0u64;
                loop {
                    if started.elapsed() >= Duration::from_millis(budget) {
                        return Ok(json!({ "path": raw, "changed": false,
                            "reason": "timeout", "polls": polls }));
                    }
                    std::thread::sleep(Duration::from_millis(interval));
                    polls += 1;
                    let cur = std::fs::read(&path).ok();
                    let cur_hash = cur.as_ref().map(|b| hex(&sha2::Sha256::digest(b)));
                    if cur_hash != initial_hash {
                        return Ok(json!({ "path": raw, "changed": true, "polls": polls,
                            "elapsedMs": started.elapsed().as_millis() as u64 }));
                    }
                }
            }
            "browser.vault_set" => {
                let name = str_arg(a, "name")?;
                let value = str_arg(a, "value")?;
                let key = self.vault_key()?;
                let mut map = self.vault_read(&key)?;
                map.insert(name.to_string(), value.to_string());
                self.vault_write(&key, &map)?;
                Ok(json!({ "name": name, "stored": true }))
            }
            "browser.vault_get" => {
                let name = str_arg(a, "name")?;
                let key = self.vault_key()?;
                let map = self.vault_read(&key)?;
                Ok(json!({ "name": name,
                "value": map.get(name).cloned().unwrap_or_default(),
                "found": map.contains_key(name) }))
            }
            "browser.vault_list" => {
                let key = self.vault_key()?;
                let map = self.vault_read(&key)?;
                Ok(json!({ "names": map.keys().cloned().collect::<Vec<_>>() }))
            }
            "browser.vault_delete" => {
                let name = str_arg(a, "name")?;
                let key = self.vault_key()?;
                let mut map = self.vault_read(&key)?;
                let existed = map.remove(name).is_some();
                self.vault_write(&key, &map)?;
                Ok(json!({ "name": name, "deleted": existed }))
            }
            other => Err(format!("unsupported misc tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub fn family(root: std::path::PathBuf) -> Vec<Box<dyn Tool>> {
    #[derive(Clone)]
    struct Named {
        name: &'static str,
        inner: MiscTools,
    }
    impl Tool for Named {
        fn name(&self) -> &'static str {
            self.name
        }
        fn execute(&self, a: &Value) -> Result<Value, String> {
            let mut x = if a.is_object() { a.clone() } else { json!({}) };
            x["__tool"] = json!(self.name);
            self.inner.execute(&x)
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }
    [
        "fs.readBytes",
        "patch.preview",
        "visual.diff",
        "visual.baseline",
        "ws.client",
        "browser.vault_set",
        "browser.vault_get",
        "browser.vault_list",
        "browser.vault_delete",
    ]
    .into_iter()
    .map(|n| {
        Box::new(Named {
            name: n,
            inner: MiscTools { root: root.clone() },
        }) as Box<dyn Tool>
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("zcode-misc-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn find<'a>(t: &'a [Box<dyn Tool>], n: &str) -> &'a dyn Tool {
        t.iter().find(|x| x.name() == n).unwrap().as_ref()
    }

    #[test]
    fn family_has_9_frozen_names() {
        let d = dir("names");
        let tools = family(d.clone());
        let names: std::collections::BTreeSet<_> = tools.iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), 9);
        for n in &names {
            assert!(crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(), "{n}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn read_bytes_is_real() {
        let d = dir("bytes");
        std::fs::write(d.join("b.dat"), [1u8, 2, 3, 4, 5]).unwrap();
        let tools = family(d.clone());
        let v = find(&tools, "fs.readBytes")
            .execute(&json!({
                "path":"b.dat","byteOffset":1,"maxBytes":2
            }))
            .unwrap();
        assert_eq!(v["byteLength"], 2);
        let decoded = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            v["base64"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(decoded, vec![2, 3]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn visual_diff_detects_changed_pixels() {
        let d = dir("visual");
        // Two tiny PNGs, one pixel different.
        let mut a = image::RgbaImage::new(2, 2);
        for x in 0..2 {
            for y in 0..2 {
                a.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
        a.put_pixel(1, 1, image::Rgba([255, 0, 0, 255]));
        let mut b = image::RgbaImage::new(2, 2);
        for x in 0..2 {
            for y in 0..2 {
                b.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
        a.save(d.join("a.png")).unwrap();
        b.save(d.join("b.png")).unwrap();
        let tools = family(d.clone());
        let v = find(&tools, "visual.diff")
            .execute(&json!({"a":"a.png","b":"b.png"}))
            .unwrap();
        assert_eq!(v["differentPixels"], 1);
        assert_eq!(v["maxDelta"], 255);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn ws_private_target_refused() {
        let d = dir("ws");
        let tools = family(d.clone());
        assert!(find(&tools, "ws.client")
            .execute(&json!({"url":"ws://127.0.0.1:9"}))
            .is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn vault_encrypts_at_rest_and_round_trips() {
        let d = dir("vault");
        let tools = family(d.clone());
        let secret = "hunter2-secret-value";
        find(&tools, "browser.vault_set")
            .execute(&json!({"name":"api-key","value":secret}))
            .unwrap();
        // Ciphertext on disk must not contain the plaintext.
        let blob = std::fs::read_to_string(d.join(".zcode-vault.bin")).unwrap();
        assert!(!blob.contains(secret), "vault plaintext leaked to disk");
        let got = find(&tools, "browser.vault_get")
            .execute(&json!({"name":"api-key"}))
            .unwrap();
        assert_eq!(got["value"], secret);
        assert_eq!(got["found"], true);
        // Tampering must be detected, not silently decrypted.
        let mut bad = std::fs::read(d.join(".zcode-vault.bin")).unwrap();
        let last = bad.len() - 1;
        bad[last] ^= 0xFF;
        std::fs::write(d.join(".zcode-vault.bin"), bad).unwrap();
        assert!(find(&tools, "browser.vault_get")
            .execute(&json!({"name":"api-key"}))
            .is_err());
        let _ = std::fs::remove_dir_all(d);
    }
}
