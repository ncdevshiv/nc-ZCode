//! Benchmarks for the in-repo engine's hot paths.
//! Spec: `specs/native-tool-engine.md` §0.6. Numbers go to
//! `docs/engineering/native-tool-engine-bench.md`.

use std::hint::black_box;

use criterion::{criterion_group, criterion_main, Criterion};
use nc_code_native_tools::{Access, AuditLog, Correlation, ToolPolicy};
use serde_json::json;

fn policy_bench(c: &mut Criterion) {
    let mut g = c.benchmark_group("policy");
    g.bench_function("evaluate_known_read", |b| {
        b.iter(|| {
            ToolPolicy::evaluate(
                black_box("fs.read"),
                black_box(&json!({})),
                Access::ReadOnly,
            )
        })
    });
    g.bench_function("evaluate_known_mutate", |b| {
        b.iter(|| {
            ToolPolicy::evaluate(
                black_box("fs.write"),
                black_box(&json!({})),
                Access::ReadOnly,
            )
        })
    });
    let nested = json!({ "calls": [
        { "tool": "batch.execute", "args": { "calls": [
            { "tool": "batch.execute", "args": { "calls": [
                { "tool": "fs.write", "args": { "path": "a" } }
            ]}}
        ]}}
    ]});
    g.bench_function("evaluate_nested_batch_recursive", |b| {
        b.iter(|| {
            ToolPolicy::evaluate(
                black_box("batch.execute"),
                black_box(&nested),
                Access::ReadOnly,
            )
        })
    });
    g.bench_function("evaluate_nested_batch_sdk_shallow", |b| {
        b.iter(|| ToolPolicy::batch_mutates_shallow(black_box(&nested)))
    });
    g.finish();
}

fn audit_bench(c: &mut Criterion) {
    let dir = std::env::temp_dir().join(format!("zcode-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut g = c.benchmark_group("audit");
    g.bench_function("append", |b| {
        let log = AuditLog::new(dir.join("append.jsonl")).unwrap();
        let mut n = 0u64;
        b.iter(|| {
            n += 1;
            log.append(
                black_box("tool.call"),
                json!({"n":n}),
                Correlation::default(),
            )
            .unwrap()
        });
    });
    g.finish();
    let _ = std::fs::remove_dir_all(dir);
}

criterion_group!(benches, policy_bench, audit_bench);
criterion_main!(benches);
