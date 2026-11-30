// Run: cd packages/ui && node --import tsx --test test/appUsageModelTableSort.test.ts
// 纯逻辑覆盖：AppUsageModelTable 背后的 sortModels（可排序 per-model token 表）。
// 覆盖：数值/词典序、升降序、稳定性（平局按原始索引）、null modelId、不可变性。
import test from "node:test";
import assert from "node:assert/strict";

import { sortModels } from "../src/settings/usage-stats/appUsageFilter.js";
import type { AppUsageModelUsage } from "@zcode/shared";

function model(overrides: Partial<AppUsageModelUsage> & { modelId: string | null }): AppUsageModelUsage {
  return {
    totalTokens: 0,
    inputTokens: 0,
    outputTokens: 0,
    requestCount: 0,
    share: 0,
    ...overrides,
  };
}

// Three rows with distinct totals so numeric ordering is unambiguous.
const ROWS: AppUsageModelUsage[] = [
  model({ modelId: "gpt-5", totalTokens: 600, inputTokens: 400, outputTokens: 200, requestCount: 3, share: 0.5 }),
  model({ modelId: "claude-sonnet", totalTokens: 400, inputTokens: 300, outputTokens: 100, requestCount: 2, share: 0.34 }),
  model({ modelId: "gpt-4o", totalTokens: 200, inputTokens: 150, outputTokens: 50, requestCount: 1, share: 0.16 }),
];

test("sorts numerically by totalTokens descending by default contract", () => {
  const sorted = sortModels(ROWS, "totalTokens", "desc");
  assert.deepEqual(
    sorted.map((m) => m.modelId),
    ["gpt-5", "claude-sonnet", "gpt-4o"],
  );
});

test("flips direction to ascending for numeric keys", () => {
  const sorted = sortModels(ROWS, "totalTokens", "asc");
  assert.deepEqual(
    sorted.map((m) => m.modelId),
    ["gpt-4o", "claude-sonnet", "gpt-5"],
  );
});

test("sorts by inputTokens and outputTokens independently", () => {
  const byInput = sortModels(ROWS, "inputTokens", "desc");
  assert.deepEqual(
    byInput.map((m) => m.modelId),
    ["gpt-5", "claude-sonnet", "gpt-4o"],
  );
  const byOutput = sortModels(ROWS, "outputTokens", "desc");
  assert.deepEqual(
    byOutput.map((m) => m.modelId),
    ["gpt-5", "claude-sonnet", "gpt-4o"],
  );
});

test("sorts by requestCount ascending", () => {
  const sorted = sortModels(ROWS, "requestCount", "asc");
  assert.deepEqual(
    sorted.map((m) => m.modelId),
    ["gpt-4o", "claude-sonnet", "gpt-5"],
  );
});

test("sorts modelId lexically ascending and descending", () => {
  const asc = sortModels(ROWS, "modelId", "asc");
  assert.deepEqual(
    asc.map((m) => m.modelId),
    ["claude-sonnet", "gpt-4o", "gpt-5"],
  );
  const desc = sortModels(ROWS, "modelId", "desc");
  assert.deepEqual(
    desc.map((m) => m.modelId),
    ["gpt-5", "gpt-4o", "claude-sonnet"],
  );
});

test("treats null modelId as '__unknown__' which sorts before letters ascending", () => {
  // '_' (0x5F) < 'g' (0x67), so "__unknown__" is lexically first ascending.
  const rows: AppUsageModelUsage[] = [
    model({ modelId: "gpt-5", totalTokens: 10 }),
    model({ modelId: null, totalTokens: 20 }),
    model({ modelId: "gpt-4o", totalTokens: 30 }),
  ];
  const asc = sortModels(rows, "modelId", "asc");
  assert.deepEqual(asc.map((m) => m.modelId), [null, "gpt-4o", "gpt-5"]);
});

test("is stable — equal keys keep original index order", () => {
  const rows: AppUsageModelUsage[] = [
    model({ modelId: "a", totalTokens: 100 }),
    model({ modelId: "b", totalTokens: 100 }),
    model({ modelId: "c", totalTokens: 100 }),
  ];
  const sorted = sortModels(rows, "totalTokens", "desc");
  assert.deepEqual(
    sorted.map((m) => m.modelId),
    ["a", "b", "c"],
  );
});

test("does not mutate the input array", () => {
  const rows: AppUsageModelUsage[] = [...ROWS];
  const before = rows.map((m) => m.modelId);
  sortModels(rows, "totalTokens", "asc");
  assert.deepEqual(
    rows.map((m) => m.modelId),
    before,
  );
});

test("handles empty and single-row inputs", () => {
  assert.deepEqual(sortModels([], "totalTokens", "desc"), []);
  const single = [model({ modelId: "solo", totalTokens: 5 })];
  assert.deepEqual(sortModels(single, "totalTokens", "asc").map((m) => m.modelId), ["solo"]);
});
