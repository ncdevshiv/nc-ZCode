// 运行：cd packages/ui && node --import tsx --test test/remoteModelCatalog.test.ts
// 覆盖 Auto fetch 面板纯逻辑：并发上限池、探测结果归一、格式化与选择集拆分。
import test from "node:test";
import assert from "node:assert/strict";
import {
  PROBE_CONCURRENCY,
  confidenceLabelKey,
  formatContextWindow,
  formatLatencyMs,
  formatTokensPerSecond,
  mapWithConcurrency,
  probeErrorText,
  splitCatalogSelection,
  toProbeView,
} from "../src/settings/model-provider-section/remoteModelCatalog.js";
import type { RemoteModelCatalogEntry, RemoteModelProbeResult } from "@zcode/services";

function catalogEntry(overrides: Partial<RemoteModelCatalogEntry>): RemoteModelCatalogEntry {
  return {
    modelId: "mock/model",
    purpose: ["chat"],
    input: { text: true, image: false, video: false, audio: false, pdf: false },
    confidence: "heuristic",
    alreadyAdded: false,
    enabled: false,
    ...overrides,
  };
}

function probeResult(overrides: Partial<RemoteModelProbeResult>): RemoteModelProbeResult {
  return {
    modelId: "mock/model",
    connectivity: { ok: true, latencyMs: 120 },
    throughput: {
      ok: true,
      completionTokens: 30,
      estimated: false,
      elapsedMs: 500,
      windowSource: "generation",
      tokensPerSecond: 60,
      streamed: true,
    },
    ...overrides,
  };
}

test("mapWithConcurrency never exceeds the lane limit and preserves input order", async () => {
  let active = 0;
  let peak = 0;
  const result = await mapWithConcurrency([10, 20, 30, 40, 50], 2, async (value) => {
    active += 1;
    peak = Math.max(peak, active);
    await new Promise((resolve) => setTimeout(resolve, value % 3 === 0 ? 5 : 1));
    active -= 1;
    return value * 2;
  });
  assert.equal(peak, 2);
  assert.deepEqual(
    result.map((entry) => (entry.ok ? entry.value : null)),
    [20, 40, 60, 80, 100],
  );
});

test("mapWithConcurrency captures per-item failures without aborting the batch", async () => {
  const result = await mapWithConcurrency(["a", "b", "c"], PROBE_CONCURRENCY, async (item) => {
    if (item === "b") throw new Error("boom");
    return item.toUpperCase();
  });
  assert.equal(result[0]?.ok, true);
  assert.equal(result[0]?.ok ? result[0].value : null, "A");
  assert.equal(result[1]?.ok, false);
  assert.equal(result[1]?.ok ? null : String(result[1].error), "Error: boom");
  assert.equal(result[2]?.ok ? result[2].value : null, "C");
});

test("mapWithConcurrency handles empty input and oversized limits", async () => {
  assert.deepEqual(await mapWithConcurrency([], 4, async (v) => v), []);
  const result = await mapWithConcurrency([1, 2], 100, async (v) => v + 1);
  assert.deepEqual(
    result.map((entry) => (entry.ok ? entry.value : null)),
    [2, 3],
  );
});

test("toProbeView maps a healthy probe to ok with latency and tps", () => {
  const view = toProbeView(
    probeResult({
      toolCall: { ok: true, toolName: "get_weather", latencyMs: 90 },
      reasoning: { ok: false, channel: null, latencyMs: 90 },
    }),
  );
  assert.equal(view.status, "ok");
  assert.equal(view.latencyMs, 120);
  assert.equal(view.tokensPerSecond, 60);
  assert.equal(view.completionTokens, 30);
  assert.equal(view.toolCallOk, true);
  assert.equal(view.reasoningOk, false);
  assert.equal(view.errorText, null);
});

test("toProbeView reports connectivity failure honestly (with skipped checks)", () => {
  const view = toProbeView(
    probeResult({
      connectivity: {
        ok: false,
        latencyMs: 800,
        error: { code: "timeout", message: "upstream timed out" },
      },
      skippedChecks: ["toolCall", "reasoning", "throughput"],
      throughput: undefined,
    }),
  );
  assert.equal(view.status, "failed");
  assert.equal(view.tokensPerSecond, null);
  assert.equal(view.errorText, "upstream timed out");
});

test("toProbeView reports throughput failure as failed with the probe error", () => {
  const view = toProbeView(
    probeResult({
      throughput: {
        ok: false,
        completionTokens: 0,
        estimated: true,
        elapsedMs: 1,
        windowSource: "request",
        tokensPerSecond: 0,
        streamed: true,
        error: "rate limited",
      },
    }),
  );
  assert.equal(view.status, "failed");
  assert.equal(view.tokensPerSecond, null);
  assert.equal(view.errorText, "rate limited");
});

test("probeErrorText handles string, fact object, code-only and null", () => {
  assert.equal(probeErrorText("plain"), "plain");
  assert.equal(probeErrorText({ code: "http_5xx", message: "server exploded" }), "server exploded");
  assert.equal(probeErrorText({ code: "http_429" }), "http_429");
  assert.equal(probeErrorText(null), null);
  assert.equal(probeErrorText(undefined), null);
});

test("formatters use locale-aware compact output", () => {
  assert.equal(formatTokensPerSecond(60.25, "en-US"), "60.3");
  assert.equal(formatLatencyMs(1234.6, "en-US"), "1,235");
  assert.equal(formatContextWindow(128000, "en-US"), "128K");
  assert.equal(formatContextWindow(undefined, "en-US"), null);
  assert.equal(formatContextWindow(0, "en-US"), null);
});

test("splitCatalogSelection splits checked entries into add vs remove", () => {
  const models = [
    catalogEntry({ modelId: "new/a", alreadyAdded: false }),
    catalogEntry({ modelId: "existing/b", alreadyAdded: true }),
    catalogEntry({ modelId: "new/c", alreadyAdded: false }),
    catalogEntry({ modelId: "existing/d", alreadyAdded: true }),
  ];
  const selection = splitCatalogSelection(models, new Set(["new/a", "existing/b", "new/c"]));
  assert.deepEqual(selection.toAdd, ["new/a", "new/c"]);
  assert.deepEqual(selection.toRemove, ["existing/b"]);
});

test("confidenceLabelKey distinguishes endpoint metadata from inference", () => {
  assert.equal(
    confidenceLabelKey("catalog"),
    "settings.modelProvider.autoFetch.confidence.catalog",
  );
  assert.equal(
    confidenceLabelKey("heuristic"),
    "settings.modelProvider.autoFetch.confidence.heuristic",
  );
});

test("rich ProxyHub fields survive on the catalog entry used by the list view", () => {
  const entry = catalogEntry({
    modelId: "nous/tencent/hy4-flash",
    confidence: "catalog",
    contextWindow: 1_000_000,
    maxOutputTokens: 65_536,
    contextLengthSource: "modelsdev",
    maxOutputSource: "modelsdev",
    pricing: { inputCostPerMtok: 0.08, outputCostPerMtok: 0.32, currency: "USD" },
    thinking: { supported: true, efforts: ["low", "medium", "high", "max"] },
    reference: { score: 100, drift: ["pricing"] },
    providerPrefix: "nous",
    capabilities: { vision: true, toolCalling: true, reasoning: true, streaming: true },
  });
  assert.equal(entry.confidence, "catalog");
  assert.equal(entry.pricing?.inputCostPerMtok, 0.08);
  assert.equal(entry.thinking?.efforts?.length, 4);
  assert.deepEqual(entry.reference?.drift, ["pricing"]);
  assert.equal(entry.providerPrefix, "nous");
  assert.equal(entry.capabilities?.vision, true);
});

test("sync pruning semantics: reported ids kept, absent non-builtin removed, builtin reserved", () => {
  // Mirrors settings.rs::sync_remote_models — pure set logic, no I/O.
  const reported = new Set(["a", "b"]);
  const reserved = new Set(["builtin-x"]);
  const personal = ["a", "stale-1", "builtin-x", "stale-2"];
  const kept = personal.filter((id) => reported.has(id) || reserved.has(id));
  const removed = personal.filter((id) => !kept.includes(id));
  assert.deepEqual(kept, ["a", "builtin-x"]);
  assert.deepEqual(removed, ["stale-1", "stale-2"]);
});
