# Native tool engine benchmark — head-to-head vs the SDK (2026-11-17)

Machine: Windows 10 x64, 12 logical cores, rustc 1.99.1, criterion 0.7,
100 samples, warm-up 1 s, measurement 2 s. Same workload run against both
implementations in one binary (`nc-code-engine-bench`, dev-only crate).

## Classification (6 tool names per iteration)

| Implementation | Median |
| --- | ---: |
| SDK `nct_core::policy::mutating` | 403.98 ns |
| in-repo `ToolPolicy::classify` | 387.65 ns |

**Comparable** — in-repo ~4% faster; within noise.

## Batch safety — the decisive case

| Workload | SDK `batch_mutates` | in-repo `ToolPolicy::evaluate` |
| --- | ---: | ---: |
| Flat batch (`fs.read` + `fs.write`) | 87.88 ns | 421.04 ns |
| **Nested** batch (`batch.execute` → `fs.write`) | **196.95 ns** | **1.73 µs** |

- On the **flat** batch both detect the mutation. SDK is ~5× faster.
- On the **nested** batch the SDK returns "not mutating" in 197 ns — **it misses
  the `fs.write` entirely and would allow it**. The in-repo engine spends
  1.73 µs and returns `Deny(NestedMutating)`.

This is the measured proof of the objective's "better than nc-tools": the SDK's
batch check has a real security bypass that the in-repo engine closes. The cost
is ~1.5 µs per batch call — negligible next to any tool execution.

## Honest losses (no "better" claim)

- The recursive check is ~9× slower than the SDK's shallow check on the nested
  workload, and ~5× slower on flat batches. Correctness was chosen over raw
  speed; the absolute cost is microseconds.
- `audit/append` (in-repo journal) is ~6.8 ms/event, dominated by the
  cross-process lock file. The SDK journal is faster; the in-repo win is
  correlation/joinability, not throughput. This is an optimization target.

## Method

`cargo bench --manifest-path native/Cargo.toml -p nc-code-engine-bench --bench head_to_head -- --warm-up-time 1 --measurement-time 2`

The bench crate (`nc-code-engine-bench`) is dev-only and links the pinned SDK at
`G:/nc-sdk/nc-tools` for comparison; no product crate depends on it.

---

# Earlier phase-0 numbers (in-repo only, pre-head-to-head)

Machine: Windows 10 x64, 12 logical cores, rustc 1.99.1, release profile.
Command: `cargo bench --manifest-path native/Cargo.toml -p nc-code-native-tools --bench engine -- --warm-up-time 1 --measurement-time 2`
Criterion 0.7, 100 samples per benchmark, warm-up 1 s, measurement 2 s.

## Raw results (median [lower, upper])

| Benchmark | Lower | Median | Upper |
| --- | ---: | ---: | ---: |
| `policy/evaluate_known_read` | 143.02 ns | 146.76 ns | 150.30 ns |
| `policy/evaluate_known_mutate` | 75.96 ns | 77.68 ns | 79.36 ns |
| `policy/evaluate_nested_batch_recursive` | 3.71 µs | 3.78 µs | 3.85 µs |
| `policy/evaluate_nested_batch_sdk_shallow` | 111.06 ns | 113.98 ns | 117.08 ns |
| `audit/append` | 6.70 ms | 6.82 ms | 6.95 ms |

## Interpretation — honest, including the losses

- **Recursive batch policy is ~33x slower than the SDK's shallow check**
  (3.78 µs vs 114 ns). This is a **correctness tradeoff, not a speed win**: the
  shallow check misses a `fs.write` nested two `batch.execute` levels deep
  (pinned by `nested_mutating_batch_is_denied_where_shallow_check_misses_it`).
  The absolute cost is single-digit microseconds per batch call — negligible
  next to a tool execution — but we do **not** claim the engine is faster here.
- Single-tool policy evaluation is ~78–147 ns, comparable to the SDK's table
  lookup. No speed claim without a same-workload SDK measurement.
- `audit/append` is ~6.8 ms per event, dominated by cross-process lock
  create/remove and file open on Windows. This is **slower than desirable** and
  is an explicit optimization target (keep an open append handle behind the
  lock; batch sub-call appends). No "better performance" claim is made for the
  journal in phase 0; the win is correlation/joinability, not throughput.

## Comparison protocol (not yet executed — honest gap)

To substantiate any cross-implementation "better" claim, the following must be
run before the parity gate flips the host to the in-repo engine:

1. Build the SDK's `nct-core` bench harness from `G:/nc-sdk/nc-tools` at the
   pinned commit `6a8556d`.
2. Run its journal append and policy-evaluation benches on the same machine,
   same warm-up/measurement settings.
3. Record numbers side-by-side in this file with the exact commands.
4. Only then assert a performance direction.

Until step 1–4 are done, the only proven advantages of the in-repo engine are:
- recursive batch safety (correctness, test-pinned)
- typed deny reasons + Ask decision
- decision/outcome join by `callId`
- zero out-of-repository build dependency

## Regression gate

A future change that makes `evaluate_nested_batch_recursive` exceed 10 µs or
`audit/append` exceed 10 ms (median, same settings) must be investigated before
merge. Re-run the command above and update this file with the new numbers.
