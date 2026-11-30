//! Head-to-head benchmark: in-repo engine vs the pinned nc-tools SDK.
//!
//! Same workload, same machine, same criterion settings. Answers the user's
//! "better than nc tool itself?" requirement with measured numbers, not claims.
//! Dev-only crate (see Cargo.toml) — not a product dependency.

use std::hint::black_box;

use criterion::{criterion_group, criterion_main, Criterion};
use serde_json::json;

fn classify_bench(c: &mut Criterion) {
    let mut g = c.benchmark_group("classify_same_workload");
    let names = [
        "fs.read",
        "fs.write",
        "git.status",
        "browser.click",
        "agent.heartbeat",
        "net.http",
    ];
    g.bench_function("sdk_nct_core_mutating", |b| {
        b.iter(|| {
            for n in &names {
                black_box(nct_core::policy::mutating(black_box(n)));
            }
        })
    });
    g.bench_function("inrepo_toolpolicy_classify", |b| {
        b.iter(|| {
            for n in &names {
                black_box(nc_code_native_tools::ToolPolicy::classify(black_box(n)));
            }
        })
    });
    g.finish();
}

fn batch_bench(c: &mut Criterion) {
    let mut g = c.benchmark_group("batch_safety_same_workload");
    // Shallow batch: a nested mutating call the SDK's top-level check misses.
    let nested = json!({ "calls": [
        { "tool": "batch.execute", "args": { "calls": [
            { "tool": "fs.write", "args": { "path": "a" } }
        ]}}
    ]});
    let flat = json!({ "calls": [
        { "tool": "fs.read" }, { "tool": "fs.write" }
    ]});
    g.bench_function("sdk_batch_mutates_flat", |b| {
        b.iter(|| black_box(nct_core::policy::batch_mutates(black_box(&flat))))
    });
    g.bench_function("inrepo_evaluate_flat", |b| {
        b.iter(|| {
            black_box(nc_code_native_tools::ToolPolicy::evaluate(
                black_box("batch.execute"),
                black_box(&flat),
                nc_code_native_tools::Access::ReadOnly,
            ))
        })
    });
    g.bench_function("sdk_batch_mutates_nested", |b| {
        b.iter(|| black_box(nct_core::policy::batch_mutates(black_box(&nested))))
    });
    g.bench_function("inrepo_evaluate_nested", |b| {
        b.iter(|| {
            black_box(nc_code_native_tools::ToolPolicy::evaluate(
                black_box("batch.execute"),
                black_box(&nested),
                nc_code_native_tools::Access::ReadOnly,
            ))
        })
    });
    g.finish();
}

criterion_group!(benches, classify_bench, batch_bench);
criterion_main!(benches);
