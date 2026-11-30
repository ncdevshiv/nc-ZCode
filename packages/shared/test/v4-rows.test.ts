// 运行：node --import tsx --test packages/shared/test/v4-rows.test.ts
// 覆盖 assistantText 行的 additive `throughput` 字段（specs/model-catalog-and-tps.md §3）：
// Rust host 在 terminal upsert 上附带测量值；旧 snapshot / 旧客户端不得因该字段破坏解析。
import test from "node:test";
import assert from "node:assert/strict";
import { assistantTextRowSchema } from "../src/zcode-protocol-v4/rows.js";

const baseRow = {
  rowId: 1,
  turnId: "turn-1",
  createdAt: 1700000000000,
  createdAtSeq: 1,
  kind: "assistantText",
  text: "hello",
  state: "complete",
};

test("assistantText row keeps the measured throughput object", () => {
  const row = assistantTextRowSchema.parse({
    ...baseRow,
    throughput: {
      completionTokens: 24,
      elapsedMs: 120,
      tokensPerSecond: 200,
      windowSource: "generation",
      estimated: false,
    },
  });
  assert.equal(row.throughput?.completionTokens, 24);
  assert.equal(row.throughput?.elapsedMs, 120);
  assert.equal(row.throughput?.tokensPerSecond, 200);
  assert.equal(row.throughput?.windowSource, "generation");
  assert.equal(row.throughput?.estimated, false);
});

test("assistantText row without throughput stays valid (old snapshots/clients)", () => {
  const row = assistantTextRowSchema.parse({ ...baseRow });
  assert.equal(row.throughput, undefined);
});

test("assistantText row tolerates a partial throughput object and strips unknown keys", () => {
  const row = assistantTextRowSchema.parse({
    ...baseRow,
    model: "mock-model",
    someFutureKey: 1,
    throughput: { completionTokens: 7, elapsedMs: 35, tokensPerSecond: 200 },
  });
  assert.equal((row as Record<string, unknown>).someFutureKey, undefined);
  assert.equal(row.model, "mock-model");
  assert.equal(row.throughput?.windowSource, undefined);
  assert.equal(row.throughput?.tokensPerSecond, 200);
});

test("assistantText row rejects a malformed throughput object", () => {
  const result = assistantTextRowSchema.safeParse({
    ...baseRow,
    throughput: { completionTokens: "many" },
  });
  assert.equal(result.success, false);
});
