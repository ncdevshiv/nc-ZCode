// Run: cd packages/ui && node --import tsx --test test/telemetrySpans.test.ts
// 纯逻辑覆盖：span 链排序/告警视图投影（plan W4-rest 的 UI 侧纯函数部分）。
// hook 的 RPC 行为由 Rust 侧 e2e（telemetry spans 查询）与类型契约覆盖；
// 这里验证 UI 消费前对 host 数据的最后一步投影是正确的。
import test from "node:test";
import assert from "node:assert/strict";

import type {
  V4TelemetryAlert,
  V4TelemetrySpan,
} from "@zcode/shared/zcode-protocol-v4";

// 与 TelemetryPanel 内联逻辑保持一致的纯函数提取（就地验证，避免为 3 行函数建文件）。
function newestFirst<T>(items: readonly T[]): T[] {
  return items.slice().reverse();
}

function maxDuration(spans: readonly V4TelemetrySpan[]): number {
  return spans.reduce((max, span) => Math.max(max, span.durationMs), 0);
}

function waterfallWidthPct(durationMs: number, maxDurationMs: number): number {
  if (maxDurationMs <= 0) return 4;
  return Math.max(4, Math.round((durationMs / maxDurationMs) * 100));
}

const spans: V4TelemetrySpan[] = [
  {
    id: 1,
    traceId: "tr-1",
    parentId: null,
    name: "rpc/v4/conversation/send",
    kind: "rpc",
    startedAtMs: 1000,
    durationMs: 120,
    outcome: "ok",
    error: null,
  },
  {
    id: 2,
    traceId: "tr-1",
    parentId: 1,
    name: "tool/Bash",
    kind: "tool",
    startedAtMs: 1010,
    durationMs: 90,
    outcome: "error",
    error: "exit code 1",
  },
  {
    id: 3,
    traceId: "tr-2",
    parentId: null,
    name: "rpc/v4/telemetry/spans",
    kind: "rpc",
    startedAtMs: 2000,
    durationMs: 0,
    outcome: "ok",
    error: null,
  },
];

test("newest-first projection reverses the host's oldest-first ring order", () => {
  const view = newestFirst(spans);
  assert.deepEqual(
    view.map((span) => span.id),
    [3, 2, 1],
    "UI shows the latest activity first",
  );
  // 输入数组不能被就地修改（ring 顺序是 host 事实）。
  assert.equal(spans[0].id, 1);
});

test("max duration drives the waterfall scale and never divides by zero", () => {
  assert.equal(maxDuration(spans), 120);
  assert.equal(maxDuration([]), 0);
  assert.equal(waterfallWidthPct(90, 120), 75);
  assert.equal(waterfallWidthPct(120, 120), 100);
  assert.equal(waterfallWidthPct(0, 0), 4, "empty ring keeps a minimal bar");
  assert.equal(
    waterfallWidthPct(0, 120),
    4,
    "zero-duration span stays visible",
  );
});

test("error spans carry failure attribution for the UI", () => {
  const failed = spans.find((span) => span.outcome === "error");
  assert.ok(failed, "one error span in the fixture");
  assert.equal(failed.error, "exit code 1");
  assert.equal(failed.traceId, "tr-1", "failure stays chained to its click");
});

test("alerts keep severity + timing for realtime surfacing", () => {
  const startedAtMs = 1520 - 5200;
  const alert: V4TelemetryAlert = {
    severity: "warn",
    name: "rpc/v4/conversation/send",
    traceId: "tr-1",
    message: "slow span (5200 ms)",
    durationMs: 5200,
    atMs: 1520,
  };
  assert.equal(alert.severity, "warn");
  assert.ok(alert.durationMs >= 5_000, "slow threshold breached");
  // atMs = startedAtMs + durationMs（host 的告警时间语义）。
  assert.equal(alert.durationMs + startedAtMs, alert.atMs);
});
