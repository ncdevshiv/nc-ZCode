// Auto fetch 面板的纯逻辑：并发上限池、探测结果归一、格式化与选择集拆分。
// 全部为无副作用纯函数，便于 node:test 直接覆盖（test/remoteModelCatalog.test.ts）。
import type { RemoteModelCatalogEntry, RemoteModelProbeResult } from "@zcode/services";

/** 探测并发上限默认值（specs/model-catalog-and-tps.md §1.4：default concurrency 4）。 */
export const PROBE_CONCURRENCY = 4;

export type Settled<T> = { ok: true; value: T } | { ok: false; error: unknown };

/**
 * 以固定并发上限跑完所有任务，结果按输入顺序返回；单个任务失败不影响其他任务，
 * 失败以 Settled 落在对应下标，由调用方决定如何展示（失败是产品事实，不静默跳过）。
 */
export async function mapWithConcurrency<T, R>(
  items: readonly T[],
  limit: number,
  worker: (item: T, index: number) => Promise<R>,
): Promise<Settled<R>[]> {
  const results: Settled<R>[] = [];
  let cursor = 0;
  const lanes = Math.max(1, Math.min(limit, items.length));
  const runLane = async (): Promise<void> => {
    while (cursor < items.length) {
      const index = cursor;
      cursor += 1;
      try {
        results[index] = { ok: true, value: await worker(items[index]!, index) };
      } catch (error) {
        results[index] = { ok: false, error };
      }
    }
  };
  await Promise.all(Array.from({ length: lanes }, () => runLane()));
  return results;
}

/** 单个模型的探测展示态：状态 + 延迟 + 吐字速度 + 工具/思考事实 + 失败原因。 */
export interface RemoteModelProbeView {
  status: "ok" | "failed";
  latencyMs: number | null;
  tokensPerSecond: number | null;
  completionTokens: number | null;
  toolCallOk: boolean | null;
  reasoningOk: boolean | null;
  errorText: string | null;
}

/**
 * 把 Rust probeRemoteModel 结果归一为 UI 展示态。
 * ok = 连通性通过且（若跑了吞吐探测）吞吐通过；toolCall/reasoning 是事实展示，
 * 不支持不等于失败，不并入 status。
 */
export function toProbeView(result: RemoteModelProbeResult): RemoteModelProbeView {
  const connectivity = result.connectivity;
  const throughput = result.throughput;
  const throughputFailed = throughput ? !throughput.ok : false;
  const status: RemoteModelProbeView["status"] =
    connectivity.ok && !throughputFailed ? "ok" : "failed";
  const errorSource = connectivity.ok
    ? (throughput?.error ?? (throughputFailed ? true : null))
    : connectivity.error;
  return {
    status,
    latencyMs: typeof connectivity.latencyMs === "number" ? connectivity.latencyMs : null,
    tokensPerSecond:
      throughput && typeof throughput.tokensPerSecond === "number" && throughput.ok
        ? throughput.tokensPerSecond
        : null,
    completionTokens:
      throughput && typeof throughput.completionTokens === "number"
        ? throughput.completionTokens
        : null,
    toolCallOk: result.toolCall ? result.toolCall.ok : null,
    reasoningOk: result.reasoning ? result.reasoning.ok : null,
    errorText: connectivity.ok && !throughputFailed ? null : probeErrorText(errorSource),
  };
}

/** probe 的 error 可能是字符串、failure_facts 对象或 null；按原样取出可读文本，不编造。 */
export function probeErrorText(error: unknown): string | null {
  if (error == null) return null;
  if (typeof error === "string") return error;
  if (typeof error === "object") {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string" && message.length > 0) return message;
    const code = (error as { code?: unknown }).code;
    if (typeof code === "string" && code.length > 0) return code;
    try {
      return JSON.stringify(error);
    } catch {
      return String(error);
    }
  }
  return String(error);
}

export function formatTokensPerSecond(value: number, locale: string): string {
  return new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(value);
}

export function formatLatencyMs(value: number, locale: string): string {
  return new Intl.NumberFormat(locale, { maximumFractionDigits: 0 }).format(value);
}

/** 上下文窗口紧凑展示：128000 → "128K"。 */
export function formatContextWindow(tokens: number | undefined, locale: string): string | null {
  if (typeof tokens !== "number" || !Number.isFinite(tokens) || tokens <= 0) return null;
  return new Intl.NumberFormat(locale, {
    notation: "compact",
    maximumFractionDigits: 1,
  }).format(tokens);
}

export interface RemoteCatalogSelection {
  /** 选中且尚未添加 → 走 addRemoteModels。 */
  toAdd: string[];
  /** 选中的已添加模型 → 走 deletePersonalModels。 */
  toRemove: string[];
}

/** 把勾选集合按 alreadyAdded 拆成 Add / Remove 两组（spec §1.3）。 */
export function splitCatalogSelection(
  models: readonly RemoteModelCatalogEntry[],
  selected: ReadonlySet<string>,
): RemoteCatalogSelection {
  const toAdd: string[] = [];
  const toRemove: string[] = [];
  for (const model of models) {
    if (!selected.has(model.modelId)) continue;
    (model.alreadyAdded ? toRemove : toAdd).push(model.modelId);
  }
  return { toAdd, toRemove };
}

export function confidenceLabelKey(confidence: RemoteModelCatalogEntry["confidence"]): string {
  return confidence === "catalog"
    ? "settings.modelProvider.autoFetch.confidence.catalog"
    : "settings.modelProvider.autoFetch.confidence.heuristic";
}

/** 单模型在面板里的探测生命周期：pending → running → done（含失败事实）。 */
export type RemoteModelProbeState =
  | { phase: "pending" }
  | { phase: "running" }
  | { phase: "done"; view: RemoteModelProbeView };

/** RPC 本身抛错（通道/参数层）也归一为 done+failed，行内如实展示原始错误文本。 */
export function probeStateFromSettled(
  settled: Settled<RemoteModelProbeResult>,
): RemoteModelProbeState {
  if (settled.ok) {
    return { phase: "done", view: toProbeView(settled.value) };
  }
  return {
    phase: "done",
    view: {
      status: "failed",
      latencyMs: null,
      tokensPerSecond: null,
      completionTokens: null,
      toolCallOk: null,
      reasoningOk: null,
      errorText: probeErrorText(settled.error) ?? "probe failed",
    },
  };
}
