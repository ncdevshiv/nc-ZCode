//! `git.*` family — all 13 tools, real `git` subprocess with argv (no shell).
//!
//! Enhancement over the SDK: every call resolves `repo` through workspace
//! containment, uses `--` separators where paths are involved, and refuses to
//! run outside a git work tree. No shell interpolation anywhere.

use std::path::PathBuf;
use std::process::Command;

use serde_json::{json, Value};

use crate::engine::Tool;
use crate::fs::FsTools;

fn dispatch(args: &Value) -> &str {
    args.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("git.status")
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required arg: {key}"))
}

fn bool_arg(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

#[derive(Clone)]
pub struct GitTools {
    pub root: PathBuf,
}

impl GitTools {
    fn repo(&self, args: &Value) -> Result<PathBuf, String> {
        let raw = args.get("repo").and_then(Value::as_str).unwrap_or(".");
        FsTools::new(self.root.clone()).resolve(raw)
    }

    fn run(&self, args: &Value, sub: &[&str]) -> Result<Value, String> {
        let repo = self.repo(args)?;
        let output = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(sub)
            .output()
            .map_err(|e| format!("spawn git: {e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        if !output.status.success() {
            return Err(format!("git failed ({}): {}", output.status, stderr.trim()));
        }
        Ok(json!({
            "stdout": stdout,
            "stderr": stderr,
            "exitCode": output.status.code().unwrap_or(0)
        }))
    }
}

impl Tool for GitTools {
    fn name(&self) -> &'static str {
        "git.status"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let tool = dispatch(args);
        match tool {
            "git.status" => self.run(args, &["status", "--porcelain"]),
            "git.diff" => {
                let path = args.get("path").and_then(Value::as_str);
                match path {
                    Some(p) => {
                        // Validate containment of the path argument.
                        FsTools::new(self.root.clone()).resolve(p)?;
                        self.run(args, &["diff", "--", p])
                    }
                    None => self.run(args, &["diff"]),
                }
            }
            "git.log" => {
                let mut cmd = vec!["log".to_string(), "--oneline".to_string()];
                if let Some(n) = args.get("maxCount").and_then(Value::as_u64) {
                    cmd.push(format!("-n{n}"));
                }
                if let Some(a) = args.get("author").and_then(Value::as_str) {
                    cmd.push(format!("--author={a}"));
                }
                if let Some(g) = args.get("grep").and_then(Value::as_str) {
                    cmd.push(format!("--grep={g}"));
                }
                if bool_arg(args, "withStat") {
                    cmd.push("--stat".to_string());
                }
                let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
                self.run(args, &refs)
            }
            "git.blame" => {
                let path = str_arg(args, "path")?;
                FsTools::new(self.root.clone()).resolve(path)?;
                let mut cmd = vec!["blame".to_string()];
                if let Some(s) = args.get("lineStart").and_then(Value::as_u64) {
                    cmd.push(format!(
                        "-L{s},{}",
                        args.get("lineEnd").and_then(Value::as_u64).unwrap_or(s)
                    ));
                }
                cmd.push("--".to_string());
                cmd.push(path.to_string());
                let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
                self.run(args, &refs)
            }
            "git.add" => {
                let paths = args
                    .get("paths")
                    .and_then(Value::as_array)
                    .ok_or("missing paths")?;
                let mut cmd = vec!["add".to_string(), "--".to_string()];
                for p in paths {
                    let s = p.as_str().ok_or("path entry must be a string")?;
                    FsTools::new(self.root.clone()).resolve(s)?;
                    cmd.push(s.to_string());
                }
                let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
                self.run(args, &refs)
            }
            "git.commit" => {
                let message = str_arg(args, "message")?;
                let mut cmd = vec!["commit".to_string(), "-m".to_string(), message.to_string()];
                if bool_arg(args, "amend") {
                    cmd.push("--amend".to_string());
                }
                let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
                self.run(args, &refs)
            }
            "git.branch" => {
                let mut cmd = vec!["branch".to_string()];
                if let Some(name) = args.get("name").and_then(Value::as_str) {
                    cmd.push(name.to_string());
                }
                let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
                self.run(args, &refs)
            }
            "git.checkout" => {
                let branch = str_arg(args, "branch")?;
                let mut cmd = vec!["checkout".to_string()];
                if bool_arg(args, "create") {
                    cmd.push("-b".to_string());
                }
                cmd.push(branch.to_string());
                let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
                self.run(args, &refs)
            }
            "git.cherryPick" => {
                let commits = args
                    .get("commits")
                    .and_then(Value::as_array)
                    .ok_or("missing commits")?;
                if bool_arg(args, "abort") {
                    return self.run(args, &["cherry-pick", "--abort"]);
                }
                let mut cmd = vec!["cherry-pick".to_string()];
                if bool_arg(args, "noCommit") {
                    cmd.push("--no-commit".to_string());
                }
                for c in commits {
                    cmd.push(c.as_str().ok_or("commit must be a string")?.to_string());
                }
                let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
                self.run(args, &refs)
            }
            "git.tag" => {
                let op = args.get("op").and_then(Value::as_str).unwrap_or("list");
                match op {
                    "create" => {
                        let name = str_arg(args, "name")?;
                        let mut cmd = vec!["tag".to_string()];
                        if let Some(m) = args.get("message").and_then(Value::as_str) {
                            cmd.push("-m".to_string());
                            cmd.push(m.to_string());
                        }
                        cmd.push(name.to_string());
                        if let Some(t) = args.get("target").and_then(Value::as_str) {
                            cmd.push(t.to_string());
                        }
                        let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
                        self.run(args, &refs)
                    }
                    "delete" => self.run(args, &["tag", "-d", str_arg(args, "name")?]),
                    _ => self.run(args, &["tag", "--list"]),
                }
            }
            "git.stash" => {
                let op = args.get("op").and_then(Value::as_str).unwrap_or("push");
                match op {
                    "pop" => self.run(args, &["stash", "pop"]),
                    "apply" => self.run(args, &["stash", "apply"]),
                    "drop" => {
                        let s = args.get("stash").and_then(Value::as_str).unwrap_or("");
                        self.run(args, &["stash", "drop", s])
                    }
                    "list" => self.run(args, &["stash", "list"]),
                    _ => {
                        let mut cmd = vec!["stash".to_string(), "push".to_string()];
                        if let Some(m) = args.get("message").and_then(Value::as_str) {
                            cmd.push("-m".to_string());
                            cmd.push(m.to_string());
                        }
                        let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
                        self.run(args, &refs)
                    }
                }
            }
            "git.pull" => {
                let mut cmd = vec!["pull".to_string()];
                if bool_arg(args, "ffOnly") {
                    cmd.push("--ff-only".to_string());
                }
                if let Some(r) = args.get("remote").and_then(Value::as_str) {
                    cmd.push(r.to_string());
                }
                if let Some(b) = args.get("branch").and_then(Value::as_str) {
                    cmd.push(b.to_string());
                }
                let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
                self.run(args, &refs)
            }
            "git.push" => {
                let mut cmd = vec!["push".to_string()];
                if bool_arg(args, "setUpstream") {
                    cmd.push("-u".to_string());
                }
                if let Some(r) = args.get("remote").and_then(Value::as_str) {
                    cmd.push(r.to_string());
                }
                if let Some(b) = args.get("branch").and_then(Value::as_str) {
                    cmd.push(b.to_string());
                }
                let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
                self.run(args, &refs)
            }
            other => Err(format!("unsupported git tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub fn family(root: PathBuf) -> Vec<Box<dyn Tool>> {
    #[derive(Clone)]
    struct Named {
        name: &'static str,
        inner: GitTools,
    }
    impl Tool for Named {
        fn name(&self) -> &'static str {
            self.name
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn execute(&self, args: &Value) -> Result<Value, String> {
            let mut a = if args.is_object() {
                args.clone()
            } else {
                json!({})
            };
            a["__tool"] = json!(self.name);
            self.inner.execute(&a)
        }
    }
    [
        "git.status",
        "git.diff",
        "git.log",
        "git.blame",
        "git.add",
        "git.commit",
        "git.branch",
        "git.checkout",
        "git.cherryPick",
        "git.tag",
        "git.stash",
        "git.pull",
        "git.push",
    ]
    .into_iter()
    .map(|name| {
        Box::new(Named {
            name,
            inner: GitTools { root: root.clone() },
        }) as Box<dyn Tool>
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn repo(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zcode-git-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for args in [
            vec!["init", "-q"],
            vec!["config", "user.email", "t@e.st"],
            vec!["config", "user.name", "Test"],
        ] {
            Command::new("git")
                .arg("-C")
                .arg(&d)
                .args(&args)
                .status()
                .unwrap();
        }
        std::fs::write(d.join("f.txt"), "v1\n").unwrap();
        Command::new("git")
            .arg("-C")
            .arg(&d)
            .args(["add", "f.txt"])
            .status()
            .unwrap();
        Command::new("git")
            .arg("-C")
            .arg(&d)
            .args(["commit", "-q", "-m", "init"])
            .status()
            .unwrap();
        d
    }

    fn find<'a>(tools: &'a [Box<dyn Tool>], name: &str) -> &'a dyn Tool {
        tools.iter().find(|t| t.name() == name).unwrap().as_ref()
    }

    #[test]
    fn family_has_13_frozen_names() {
        let d = repo("names");
        let names: BTreeSet<_> = family(d.clone()).iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), 13);
        for n in &names {
            assert!(crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(), "{n}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn status_log_diff_are_real() {
        let d = repo("read");
        let tools = family(d.clone());
        let status = find(&tools, "git.status").execute(&json!({})).unwrap();
        assert_eq!(status["exitCode"], 0);
        let log = find(&tools, "git.log")
            .execute(&json!({"maxCount":1}))
            .unwrap();
        assert!(log["stdout"].as_str().unwrap().contains("init"));
        std::fs::write(d.join("f.txt"), "v2\n").unwrap();
        let diff = find(&tools, "git.diff")
            .execute(&json!({"path":"f.txt"}))
            .unwrap();
        assert!(diff["stdout"].as_str().unwrap().contains("v2"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn add_commit_round_trip() {
        let d = repo("write");
        let tools = family(d.clone());
        std::fs::write(d.join("f.txt"), "v2\n").unwrap();
        find(&tools, "git.add")
            .execute(&json!({"paths":["f.txt"]}))
            .unwrap();
        find(&tools, "git.commit")
            .execute(&json!({"message":"second"}))
            .unwrap();
        let log = find(&tools, "git.log")
            .execute(&json!({"maxCount":1}))
            .unwrap();
        assert!(log["stdout"].as_str().unwrap().contains("second"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn branch_and_tag_are_real() {
        let d = repo("branch");
        let tools = family(d.clone());
        find(&tools, "git.branch")
            .execute(&json!({"name":"feature"}))
            .unwrap();
        find(&tools, "git.checkout")
            .execute(&json!({"branch":"feature"}))
            .unwrap();
        let branches = find(&tools, "git.branch").execute(&json!({})).unwrap();
        assert!(branches["stdout"].as_str().unwrap().contains("feature"));
        find(&tools, "git.tag")
            .execute(&json!({"op":"create","name":"v1"}))
            .unwrap();
        let tags = find(&tools, "git.tag")
            .execute(&json!({"op":"list"}))
            .unwrap();
        assert!(tags["stdout"].as_str().unwrap().contains("v1"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn path_containment_is_enforced() {
        let d = repo("contain");
        let tools = family(d.clone());
        assert!(find(&tools, "git.diff")
            .execute(&json!({"path":"../escape"}))
            .is_err());
        let _ = std::fs::remove_dir_all(d);
    }
}
