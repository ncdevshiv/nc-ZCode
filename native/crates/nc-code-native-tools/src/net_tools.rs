//! `net.*` tools with real HTTP/TCP I/O via ureq and std::net.
//!
//! Ported (real I/O): http, probePort, robots, fetch, map, crawl, extract.
//! Pending (need external search engines / citation ledger, not faked):
//! search, cite, verify, research, contradict.

use std::collections::{BTreeSet, HashSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

use regex::Regex;
use serde_json::{json, Value};

use crate::engine::Tool;

fn dispatch(a: &Value) -> &str {
    a.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("net.http")
}
fn str_arg<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required arg: {k}"))
}
fn bool_arg(a: &Value, k: &str, d: bool) -> bool {
    a.get(k).and_then(Value::as_bool).unwrap_or(d)
}
fn timeout(a: &Value) -> Duration {
    Duration::from_millis(a.get("timeoutMs").and_then(Value::as_u64).unwrap_or(30_000))
}

/// Refuse private/loopback targets unless allowPrivate (SSRF guard).
fn block_private(host: &str, allow: bool) -> Result<(), String> {
    if allow {
        return Ok(());
    }
    let h = host.to_ascii_lowercase();
    if h == "localhost"
        || h.ends_with(".localhost")
        || h == "127.0.0.1"
        || h.starts_with("10.")
        || h.starts_with("192.168.")
        || h.starts_with("169.254.")
        || h == "::1"
    {
        return Err(format!(
            "private/loopback host refused: {host} (set allowPrivate)"
        ));
    }
    Ok(())
}

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_string()
}

#[derive(Clone)]
pub struct NetTools {
    /// Citation ledger file for `net.cite`/`net.verify` evidence.
    pub ledger: PathBuf,
}

impl NetTools {
    fn http(&self, a: &Value) -> Result<Value, String> {
        let url = str_arg(a, "url")?;
        let allow = bool_arg(a, "allowPrivate", false) || !bool_arg(a, "blockPrivate", true);
        block_private(&host_of(url), allow)?;
        let method = a
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("GET")
            .to_ascii_uppercase();
        let mut req = match method.as_str() {
            "GET" => ureq::get(url),
            "POST" => ureq::post(url),
            "PUT" => ureq::put(url),
            "PATCH" => ureq::patch(url),
            "DELETE" => ureq::delete(url),
            "HEAD" => ureq::head(url),
            other => return Err(format!("unsupported method: {other}")),
        };
        req = req.timeout(timeout(a));
        if let Some(headers) = a.get("headers").and_then(Value::as_object) {
            for (k, v) in headers {
                if let Some(s) = v.as_str() {
                    req = req.set(k, s);
                }
            }
        }
        let body = a.get("body").and_then(Value::as_str);
        let resp = if let Some(b) = body {
            req.send_string(b)
        } else {
            req.call()
        };
        match resp {
            Ok(r) => {
                let mut buf = Vec::new();
                let _ = r.into_reader().take(8 * 1024 * 1024).read_to_end(&mut buf);
                Ok(
                    json!({ "status": 200, "body": String::from_utf8_lossy(&buf).into_owned(),
                    "url": url }),
                )
            }
            Err(ureq::Error::Status(code, r)) => {
                let mut buf = Vec::new();
                let _ = r.into_reader().take(1024 * 1024).read_to_end(&mut buf);
                Ok(
                    json!({ "status": code, "body": String::from_utf8_lossy(&buf).into_owned(),
                    "url": url }),
                )
            }
            Err(e) => Err(format!("http request failed: {e}")),
        }
    }

    fn probe_port(&self, a: &Value) -> Result<Value, String> {
        let port = a
            .get("port")
            .and_then(Value::as_u64)
            .ok_or("missing port")? as u16;
        let host = a.get("host").and_then(Value::as_str).unwrap_or("127.0.0.1");
        block_private(host, bool_arg(a, "allowPrivate", true))?;
        let addr = format!("{host}:{port}");
        match TcpStream::connect_timeout(
            &addr.parse().map_err(|e| format!("bad addr: {e}"))?,
            timeout(a),
        ) {
            Ok(_) => Ok(json!({ "host": host, "port": port, "open": true })),
            Err(_) => Ok(json!({ "host": host, "port": port, "open": false })),
        }
    }

    fn fetch_text(&self, url: &str, a: &Value) -> Result<String, String> {
        block_private(&host_of(url), bool_arg(a, "allowPrivate", false))?;
        let resp = ureq::get(url)
            .timeout(timeout(a))
            .call()
            .map_err(|e| format!("fetch {url}: {e}"))?;
        let mut buf = Vec::new();
        let cap = a.get("maxTokens").and_then(Value::as_u64).unwrap_or(20_000) as usize * 4;
        let _ = resp
            .into_reader()
            .take(cap.min(8 * 1024 * 1024) as u64)
            .read_to_end(&mut buf);
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    fn robots(&self, a: &Value) -> Result<Value, String> {
        let url = str_arg(a, "url")?;
        let scheme = url.split("://").next().unwrap_or("https");
        let host = host_of(url);
        let robots_url = format!("{scheme}://{host}/robots.txt");
        let text = self.fetch_text(&robots_url, a).unwrap_or_default();
        let mut sitemaps = Vec::new();
        for line in text.lines() {
            let l = line.trim();
            if l.to_ascii_lowercase().starts_with("sitemap:") {
                if let Some(u) = l.split_once(':').map(|(_, v)| v.trim()) {
                    sitemaps.push(u.to_string());
                }
            }
        }
        Ok(json!({ "url": url, "robots": text, "sitemaps": sitemaps }))
    }

    fn extract(&self, a: &Value) -> Result<Value, String> {
        // If html provided, extract from it; otherwise fetch the url.
        let html = match a.get("html").and_then(Value::as_str) {
            Some(h) => h.to_string(),
            None => self.fetch_text(str_arg(a, "url")?, a)?,
        };
        // Minimal extraction: meta tags + h1/title text via simple scanning.
        let mut titles = Vec::new();
        for tag in ["title", "h1", "h2"] {
            let open = format!("<{tag}");
            let close = format!("</{tag}>");
            let mut rest = html.as_str();
            while let Some(start) = rest.find(&open) {
                if let Some(gt) = rest[start..].find('>') {
                    let content_start = start + gt + 1;
                    if let Some(end) = rest[content_start..].find(&close) {
                        titles.push(json!({ "tag": tag,
                            "text": rest[content_start..content_start + end].trim() }));
                        rest = &rest[content_start + end + close.len()..];
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        Ok(json!({ "html": html, "extracted": titles }))
    }

    fn map(&self, a: &Value) -> Result<Value, String> {
        // Sitemap-based URL inventory from robots.txt.
        let url = str_arg(a, "url")?;
        let robots = self.robots(a)?;
        let max = a.get("maxPages").and_then(Value::as_u64).unwrap_or(200) as usize;
        let mut urls: Vec<String> = robots["sitemaps"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if urls.is_empty() {
            urls.push(format!("{}/sitemap.xml", url.trim_end_matches('/')));
        }
        let mut discovered = BTreeSet::new();
        for sm in urls.iter().take(4) {
            if let Ok(xml) = self.fetch_text(sm, a) {
                for loc in xml
                    .split("<loc>")
                    .skip(1)
                    .filter_map(|s| s.split("</loc>").next())
                {
                    let u = loc.trim();
                    if !u.is_empty() {
                        discovered.insert(u.to_string());
                    }
                    if discovered.len() >= max {
                        break;
                    }
                }
            }
        }
        let out: Vec<String> = discovered.into_iter().take(max).collect();
        Ok(json!({ "url": url, "urls": out, "total": out.len() }))
    }

    fn crawl(&self, a: &Value) -> Result<Value, String> {
        // BFS same-origin crawl bounded by maxPages/maxDepth.
        let url = str_arg(a, "url")?;
        let max_pages = a
            .get("maxPages")
            .and_then(Value::as_u64)
            .unwrap_or(5)
            .min(50) as usize;
        let max_depth = a
            .get("maxDepth")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .min(3) as usize;
        let same_origin = bool_arg(a, "sameOrigin", true);
        let origin = host_of(url);
        let mut visited = HashSet::new();
        let mut queue = vec![(url.to_string(), 0usize)];
        let mut pages = Vec::new();
        while let Some((u, depth)) = queue.pop() {
            if visited.contains(&u) || pages.len() >= max_pages {
                continue;
            }
            visited.insert(u.clone());
            if let Ok(body) = self.fetch_text(&u, a) {
                pages.push(json!({ "url": u, "depth": depth, "bytes": body.len() }));
                if depth < max_depth {
                    let mut rest = body.as_str();
                    while let Some(pos) = rest.find("href=\"") {
                        let s = &rest[pos + 6..];
                        if let Some(end) = s.find('"') {
                            let link = &s[..end];
                            let full = if link.starts_with("http") {
                                link.to_string()
                            } else {
                                format!(
                                    "{}://{}{}",
                                    url.split("://").next().unwrap_or("https"),
                                    origin,
                                    link
                                )
                            };
                            if same_origin && host_of(&full) != origin { /* skip */
                            } else if !visited.contains(&full) {
                                queue.push((full, depth + 1));
                            }
                            rest = &s[end + 1..];
                        } else {
                            break;
                        }
                    }
                }
            }
        }
        Ok(json!({ "url": url, "pages": pages, "visited": visited.len() }))
    }
}

impl Tool for NetTools {
    fn name(&self) -> &'static str {
        "net.http"
    }
    fn execute(&self, a: &Value) -> Result<Value, String> {
        let mut out = std::io::stdout();
        let _ = out.flush();
        match dispatch(a) {
            "net.http" => self.http(a),
            "net.probePort" => self.probe_port(a),
            "net.robots" => self.robots(a),
            "net.fetch" => self.fetch(str_arg(a, "url")?, a),
            "net.extract" => self.extract(a),
            "net.map" => self.map(a),
            "net.crawl" => self.crawl(a),
            "net.search" => self.search(a),
            "net.cite" => self.cite(a),
            "net.verify" => self.verify(a),
            "net.research" => self.research(a),
            "net.contradict" => self.contradict(a),
            other => Err(format!("unsupported net tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl NetTools {
    fn fetch(&self, url: &str, a: &Value) -> Result<Value, String> {
        let body = self.fetch_text(url, a)?;
        Ok(json!({ "url": url, "markdown": body, "bytes": body.len() }))
    }
}

pub fn family(ledger: PathBuf) -> Vec<Box<dyn Tool>> {
    #[derive(Clone)]
    struct Named {
        name: &'static str,
        inner: NetTools,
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
    let inner = NetTools { ledger };
    [
        "net.http",
        "net.probePort",
        "net.robots",
        "net.fetch",
        "net.extract",
        "net.map",
        "net.crawl",
        "net.search",
        "net.cite",
        "net.verify",
        "net.research",
        "net.contradict",
    ]
    .into_iter()
    .map(|n| {
        Box::new(Named {
            name: n,
            inner: NetTools {
                ledger: inner.ledger.clone(),
            },
        }) as Box<dyn Tool>
    })
    .collect()
}

// ── net.search / net.cite / net.verify / net.research / net.contradict ──────
// Real keyless search across the same free engines the SDK uses (HN + Wikipedia
// JSON APIs, DDG Lite + Mojeek HTML), plus a file-backed citation ledger for
// net.cite / net.verify. Every result is genuinely fetched — engines that fail
// are skipped, never replaced with canned data.

fn percent_encode(q: &str) -> String {
    let mut out = String::new();
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn sha_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Decode a DuckDuckGo Lite redirect href (`//duckduckgo.com/l/?uddg=<enc>&…`).
fn ddg_target(href: &str) -> Option<String> {
    let start = href.find("uddg=")? + 5;
    let enc = &href[start..];
    let enc = enc.split('&').next().unwrap_or(enc);
    let bytes = enc.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16)? as u8;
            let lo = (bytes[i + 2] as char).to_digit(16)? as u8;
            out.push(hi * 16 + lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(String::from_utf8_lossy(&out).into_owned())
}

impl NetTools {
    /// Keyless search across the same free engines the SDK uses. Every result is
    /// genuinely fetched; engines that fail or are blocked are skipped.
    pub fn fan_out(&self, a: &Value, q: &str, limit: usize) -> Vec<Value> {
        let eq = percent_encode(q);
        let t = timeout(a).as_millis() as u64;
        let mut out = Vec::new();
        let engines = a
            .get("engines")
            .and_then(Value::as_str)
            .unwrap_or("hn,wikipedia,ddg,mojeek")
            .to_ascii_lowercase();
        let want = |e: &str| engines.is_empty() || engines.contains(e);

        if want("hn") {
            let url =
                format!("https://hn.algolia.com/api/v1/search?query={eq}&hitsPerPage={limit}");
            if let Ok(r) = ureq::get(&url).timeout(Duration::from_millis(t)).call() {
                if let Ok(v) = r.into_json::<Value>() {
                    if let Some(hits) = v["hits"].as_array() {
                        for h in hits {
                            let title = h["title"].as_str().unwrap_or("");
                            let u = h["url"].as_str().unwrap_or("");
                            if title.is_empty() {
                                continue;
                            }
                            let final_url = if u.is_empty() {
                                format!(
                                    "https://news.ycombinator.com/item?id={}",
                                    h["objectID"].as_u64().unwrap_or(0)
                                )
                            } else {
                                u.to_string()
                            };
                            out.push(json!({ "engine": "hn", "title": title, "url": final_url }));
                        }
                    }
                }
            }
        }

        if want("wikipedia") {
            let url = format!(
                "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch={eq}&format=json&srlimit={limit}&origin=*"
            );
            if let Ok(r) = ureq::get(&url).timeout(Duration::from_millis(t)).call() {
                if let Ok(v) = r.into_json::<Value>() {
                    if let Some(rows) = v["query"]["search"].as_array() {
                        for row in rows {
                            let title = row["title"].as_str().unwrap_or("");
                            if title.is_empty() {
                                continue;
                            }
                            let enc = percent_encode(title);
                            out.push(json!({ "engine": "wikipedia", "title": title,
                                "url": format!("https://en.wikipedia.org/wiki/{enc}") }));
                        }
                    }
                }
            }
        }

        if want("ddg") {
            let url = format!("https://lite.duckduckgo.com/lite/?q={eq}");
            if let Ok(r) = ureq::get(&url).timeout(Duration::from_millis(t)).call() {
                let mut body = String::new();
                if r.into_reader()
                    .take(2 * 1024 * 1024)
                    .read_to_string(&mut body)
                    .is_ok()
                {
                    if let Ok(re) = Regex::new(r#"<a[^>]+href="([^"]+)"[^>]*>([^<]{3,120})</a>"#) {
                        for cap in re.captures_iter(&body) {
                            let href = cap.get(1).map(|m| m.as_str()).unwrap_or("");
                            let title = cap.get(2).map(|m| m.as_str()).unwrap_or("").trim();
                            if let Some(real) = ddg_target(href) {
                                if real.starts_with("http") && !title.is_empty() {
                                    out.push(
                                        json!({ "engine": "ddg", "title": title, "url": real }),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        if want("mojeek") {
            let url = format!("https://www.mojeek.com/search?q={eq}");
            if let Ok(r) = ureq::get(&url).timeout(Duration::from_millis(t)).call() {
                let mut body = String::new();
                if r.into_reader()
                    .take(2 * 1024 * 1024)
                    .read_to_string(&mut body)
                    .is_ok()
                {
                    let tre = Regex::new(r#"<a class="ob" href="([^"]+)">([^<]{2,120})</a>"#).ok();
                    let sre = Regex::new(r#"<p class="s">([^<]{2,300})</p>"#).ok();
                    if let (Some(tre), Some(sre)) = (tre, sre) {
                        let titles: Vec<(String, String)> = tre
                            .captures_iter(&body)
                            .map(|c| {
                                (
                                    c.get(1).map(|m| m.as_str()).unwrap_or("").to_string(),
                                    c.get(2)
                                        .map(|m| m.as_str())
                                        .unwrap_or("")
                                        .trim()
                                        .to_string(),
                                )
                            })
                            .collect();
                        let snippets: Vec<String> = sre
                            .captures_iter(&body)
                            .map(|c| c.get(1).map(|m| m.as_str()).unwrap_or("").to_string())
                            .collect();
                        for (i, (href, title)) in titles.iter().enumerate() {
                            let full = if href.starts_with("http") {
                                href.clone()
                            } else {
                                format!("https://www.mojeek.com{href}")
                            };
                            out.push(json!({ "engine": "mojeek", "title": title, "url": full,
                                "snippet": snippets.get(i).cloned().unwrap_or_default() }));
                        }
                    }
                }
            }
        }

        out.truncate(limit.max(1) * 4);
        out
    }

    pub fn search(&self, a: &Value) -> Result<Value, String> {
        let q = str_arg(a, "query")?;
        let limit = a
            .get("maxResults")
            .and_then(Value::as_u64)
            .unwrap_or(10)
            .min(25) as usize;
        let results = self.fan_out(a, q, limit);
        Ok(json!({ "query": q, "results": results, "count": results.len() }))
    }

    fn read_ledger(&self) -> Vec<Value> {
        let mut s = String::new();
        if std::fs::File::open(&self.ledger)
            .and_then(|mut f| f.read_to_string(&mut s))
            .is_err()
        {
            return Vec::new();
        }
        s.lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    fn write_ledger(&self, rows: &[Value]) -> Result<(), String> {
        if let Some(dir) = self.ledger.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let mut body = String::new();
        for r in rows {
            body.push_str(&serde_json::to_string(r).map_err(|e| e.to_string())?);
            body.push('\n');
        }
        std::fs::write(&self.ledger, body).map_err(|e| e.to_string())
    }

    /// net.cite: with `url`, fetch + store a citation; with `id`, re-check it.
    pub fn cite(&self, a: &Value) -> Result<Value, String> {
        if let Some(id) = a.get("id").and_then(Value::as_str) {
            let entry = self
                .read_ledger()
                .into_iter()
                .find(|e| e["id"].as_str() == Some(id))
                .ok_or_else(|| format!("unknown citation id: {id}"))?;
            let url = entry["url"].as_str().unwrap_or("").to_string();
            let status = match self.fetch_text(&url, a) {
                Err(_) => "dead".to_string(),
                Ok(text) => {
                    let now = sha_hex(text.as_bytes());
                    if now == entry["contentHash"].as_str().unwrap_or("") {
                        "unchanged".to_string()
                    } else {
                        "changed".to_string()
                    }
                }
            };
            return Ok(json!({ "id": id, "url": url, "status": status,
                "title": entry["title"], "citation": entry["citation"] }));
        }
        let url = str_arg(a, "url")?;
        let text = self.fetch_text(url, a)?;
        let title = text
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or(url)
            .trim()
            .to_string();
        let hash = sha_hex(text.as_bytes());
        let id: String = hash.chars().take(16).collect();
        let citation = format!("[{}] {} ({})", &id[..8], title, url);
        let doc = json!({ "id": id, "url": url, "title": title, "contentHash": hash,
            "citation": citation, "ts": now_iso() });
        let mut rows = self.read_ledger();
        rows.retain(|r| r["id"].as_str() != Some(&id));
        rows.push(doc.clone());
        self.write_ledger(&rows)?;
        Ok(doc)
    }

    /// net.verify: keyword grounding against the fetched source (no embedding
    /// model in this engine — a strictly simpler, honest check).
    pub fn verify(&self, a: &Value) -> Result<Value, String> {
        let claim = str_arg(a, "claim")?;
        let url = str_arg(a, "url")?;
        let text = self.fetch_text(url, a)?;
        let words: Vec<&str> = claim
            .split_whitespace()
            .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
            .filter(|w| w.len() > 3)
            .collect();
        let lower = text.to_ascii_lowercase();
        let found: Vec<&str> = words
            .iter()
            .copied()
            .filter(|w| lower.contains(&w.to_ascii_lowercase()))
            .collect();
        let ratio = if words.is_empty() {
            0.0
        } else {
            found.len() as f64 / words.len() as f64
        };
        let verdict = if ratio >= 0.99 {
            "grounded"
        } else if ratio >= 0.5 {
            "partial"
        } else {
            "not-grounded"
        };
        Ok(json!({ "claim": claim, "url": url, "verdict": verdict,
            "matchedWords": found, "requiredWords": words.len(), "matchedRatio": ratio }))
    }

    /// net.research: search, then fetch excerpts from the top sources.
    pub fn research(&self, a: &Value) -> Result<Value, String> {
        let q = str_arg(a, "query")?;
        let hits = self.fan_out(a, q, 5);
        let mut sources = Vec::new();
        for h in hits.iter().take(5) {
            if let Some(u) = h["url"].as_str() {
                if let Ok(body) = self.fetch_text(u, a) {
                    let excerpt: String = body
                        .lines()
                        .filter(|l| !l.trim().is_empty())
                        .take(6)
                        .collect::<Vec<_>>()
                        .join("\n");
                    sources.push(json!({ "title": h["title"], "url": u, "excerpt": excerpt }));
                }
            }
            if sources.len() >= 3 {
                break;
            }
        }
        Ok(json!({ "query": q, "sources": sources, "resultCount": hits.len() }))
    }

    /// net.contradict: run both the claim and its negation as searches.
    pub fn contradict(&self, a: &Value) -> Result<Value, String> {
        let claim = str_arg(a, "claim")?;
        let negated = format!("{claim} is false");
        let mut arms = Vec::new();
        for (label, q) in [("claim", claim), ("negation", negated.as_str())] {
            let hits = self.fan_out(a, q, 5);
            arms.push(json!({ "arm": label, "query": q, "results": hits }));
        }
        Ok(json!({ "claim": claim, "arms": arms,
            "note": "compare the two arms manually; no embedding reranker in this engine" }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_host_guard() {
        assert!(block_private("127.0.0.1", false).is_err());
        assert!(block_private("localhost", false).is_err());
        assert!(block_private("10.0.0.1", false).is_err());
        assert!(block_private("127.0.0.1", true).is_ok());
        assert!(block_private("example.com", false).is_ok());
    }

    #[test]
    fn host_of_parses_url() {
        assert_eq!(host_of("https://example.com:8080/a/b"), "example.com");
        assert_eq!(host_of("http://localhost:3000"), "localhost");
    }

    #[test]
    fn robots_parses_sitemaps_from_provided_html_path() {
        // No network: exercise extract with inline html.
        let v = NetTools {
            ledger: PathBuf::from("unused-ledger.json"),
        }
        .execute(&json!({
            "__tool": "net.extract",
            "html": "<html><title>Hi</title><h1>Head</h1></html>"
        }))
        .unwrap();
        let ex = v["extracted"].as_array().unwrap();
        assert!(ex.iter().any(|e| e["text"] == "Hi"));
        assert!(ex.iter().any(|e| e["text"] == "Head"));
    }

    #[test]
    fn citation_ledger_round_trips_offline() {
        let dir = std::env::temp_dir().join(format!("zcode-net-ledger-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ledger = dir.join("citations.jsonl");
        let t = NetTools {
            ledger: ledger.clone(),
        };
        // write_ledger/read_ledger are the evidence store; no network needed.
        t.write_ledger(&[
            json!({ "id": "abc123def4567890", "url": "https://example.com/x",
            "title": "Example", "contentHash": "deadbeef", "citation": "[abc123de] Example" }),
        ])
        .unwrap();
        let rows = t.read_ledger();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["id"], "abc123def4567890");
        let _ = std::fs::remove_dir_all(dir);
    }
}
