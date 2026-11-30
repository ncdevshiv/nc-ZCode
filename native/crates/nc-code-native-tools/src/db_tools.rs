//! `db.*` (3) + `test.run` (1) — real SQLite queries and real test runners.

use std::path::PathBuf;
use std::process::Command;

use rusqlite::types::Value as SqlValue;
use serde_json::{json, Value};

use crate::engine::Tool;
use crate::fs::FsTools;

fn str_arg<'a>(args: &'a Value, k: &str) -> Result<&'a str, String> {
    args.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required arg: {k}"))
}
fn dispatch(args: &Value) -> &str {
    args.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("db.query")
}

fn sql_to_json(v: &SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(i) => json!(i),
        SqlValue::Real(f) => json!(f),
        SqlValue::Text(s) => json!(s),
        SqlValue::Blob(b) => json!(base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            b
        )),
    }
}

#[derive(Clone)]
pub struct DbTools {
    pub root: PathBuf,
}

impl DbTools {
    fn db_path(&self, args: &Value) -> Result<PathBuf, String> {
        FsTools::new(self.root.clone()).resolve(str_arg(args, "path")?)
    }
}

impl Tool for DbTools {
    fn name(&self) -> &'static str {
        "db.query"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let tool = dispatch(args);
        let path = self.db_path(args)?;
        let conn = rusqlite::Connection::open(&path).map_err(|e| e.to_string())?;
        match tool {
            "db.query" | "db.exec" => {
                let sql = str_arg(args, "sql")?;
                let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
                let cols: Vec<String> = stmt
                    .column_names()
                    .into_iter()
                    .map(str::to_string)
                    .collect();
                let rows = stmt
                    .query_map(
                        [],
                        |row| -> rusqlite::Result<serde_json::Map<String, Value>> {
                            let mut map = serde_json::Map::new();
                            for (i, c) in cols.iter().enumerate() {
                                let v: SqlValue = row.get(i)?;
                                map.insert(c.clone(), sql_to_json(&v));
                            }
                            Ok(map)
                        },
                    )
                    .map_err(|e| e.to_string())?;
                let mut out = Vec::new();
                for r in rows {
                    out.push(r.map_err(|e| e.to_string())?);
                }
                Ok(json!({ "rows": out, "columns": cols, "count": out.len() }))
            }
            "db.tables" => {
                let mut stmt = conn.prepare("SELECT name, type FROM sqlite_master WHERE type IN ('table','view') ORDER BY name")
                    .map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok(json!({
                            "name": row.get::<_, String>(0)?, "type": row.get::<_, String>(1)?
                        }))
                    })
                    .map_err(|e| e.to_string())?;
                let mut out = Vec::new();
                for r in rows {
                    out.push(r.map_err(|e| e.to_string())?);
                }
                Ok(json!({ "tables": out, "total": out.len() }))
            }
            other => Err(format!("unsupported db tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[derive(Clone)]
pub struct TestTools {
    pub root: PathBuf,
}

impl Tool for TestTools {
    fn name(&self) -> &'static str {
        "test.run"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let cwd = match args.get("baseDir").and_then(Value::as_str) {
            Some(p) => FsTools::new(self.root.clone()).resolve(p)?,
            None => self.root.clone(),
        };
        let framework = args
            .get("framework")
            .and_then(Value::as_str)
            .unwrap_or("cargo");
        let (program, sub): (&str, Vec<&str>) = match framework {
            "cargo" => ("cargo", vec!["test"]),
            "pytest" => ("pytest", vec![]),
            "node" => ("node", vec!["--test"]),
            other => return Err(format!("unsupported test framework: {other}")),
        };
        let mut cmd_args = sub;
        if let Some(path) = args.get("path").and_then(Value::as_str) {
            FsTools::new(self.root.clone()).resolve(path)?;
            cmd_args.push(path);
        }
        let output = Command::new(program)
            .current_dir(&cwd)
            .args(&cmd_args)
            .output()
            .map_err(|e| format!("spawn {program}: {e}"))?;
        Ok(json!({
            "framework": framework,
            "exitCode": output.status.code().unwrap_or(-1),
            "stdout": String::from_utf8_lossy(&output.stdout).into_owned(),
            "stderr": String::from_utf8_lossy(&output.stderr).into_owned()
        }))
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub fn db_family(root: PathBuf) -> Vec<Box<dyn Tool>> {
    #[derive(Clone)]
    struct Named {
        name: &'static str,
        inner: DbTools,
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
    ["db.query", "db.exec", "db.tables"]
        .into_iter()
        .map(|n| {
            Box::new(Named {
                name: n,
                inner: DbTools { root: root.clone() },
            }) as Box<dyn Tool>
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zcode-db-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn find<'a>(t: &'a [Box<dyn Tool>], n: &str) -> &'a dyn Tool {
        t.iter().find(|x| x.name() == n).unwrap().as_ref()
    }

    #[test]
    fn db_family_has_3_frozen_names() {
        let d = dir("names");
        let names: BTreeSet<_> = db_family(d.clone()).iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), 3);
        for n in &names {
            assert!(crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(), "{n}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn db_create_insert_query_round_trip() {
        let d = dir("roundtrip");
        let tools = db_family(d.clone());
        find(&tools, "db.exec")
            .execute(&json!({
                "path":"t.db","sql":"CREATE TABLE t (id INTEGER, name TEXT)"
            }))
            .unwrap();
        find(&tools, "db.exec")
            .execute(&json!({
                "path":"t.db","sql":"INSERT INTO t VALUES (1, 'alpha')"
            }))
            .unwrap();
        let q = find(&tools, "db.query")
            .execute(&json!({
                "path":"t.db","sql":"SELECT id, name FROM t"
            }))
            .unwrap();
        assert_eq!(q["count"], 1);
        assert_eq!(q["rows"][0]["name"], "alpha");
        let tables = find(&tools, "db.tables")
            .execute(&json!({"path":"t.db"}))
            .unwrap();
        assert_eq!(tables["total"], 1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn db_path_containment_enforced() {
        let d = dir("contain");
        let tools = db_family(d.clone());
        assert!(find(&tools, "db.query")
            .execute(&json!({"path":"../x.db","sql":"SELECT 1"}))
            .is_err());
        let _ = std::fs::remove_dir_all(d);
    }
}
