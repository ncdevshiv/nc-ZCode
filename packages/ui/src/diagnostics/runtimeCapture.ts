/**
 * 客户端运行时崩溃/异常采集：把「崩溃 / 失败」证据落到 window 有界环形缓冲。
 *
 * 背景：生产构建下 renderer 日志整体关闭（见 ui/logger.ts），且此前没有任何全局
 * `error` / `unhandledrejection` 处理器；React 边界捕获的错误只转发到外部 ARMS SDK
 * （见 lib/reactErrorArmsTelemetry.ts），本地不留副本。于是诸如 `e.map is not a
 * function` 这类 section 渲染崩溃，在 fallback 一闪而过之后现场即消失，事后无从
 * 复盘。本模块补齐这一层：什么错（message）、在哪（stack/componentStack）、何时
 * （wall clock + monotonic）、为何（kind/source），以及崩溃瞬间的其它 probe 相关快照。
 *
 * 设计契约（与 specs/client-runtime-observability.md 一致）：
 * - 常驻且 prod 安全：环形写入常数级、有界、不含消息正文/用户内容；堆栈与
 *   componentStack 复用与 ARMS 同一条脱敏路径（`redactTelemetryText`）。
 * - 自身绝不成为崩溃源：所有监听/回调体 try/catch 吞掉内部异常。
 * - 幂等安装，且必须在 createRoot 之前（import 副作用，与 uiInteractionTrace 同法），
 *   因为首帧 Root 崩溃时 effect 不会执行。
 */
import { redactTelemetryText } from "@zcode/shared";
import { pushToRing, readRing } from "./ringBuffer.js";

/** 崩溃瞬间其它 probe 的相关快照（计数 + 最近一条），只读不写。 */
interface ProbeCorrelation {
  count: number;
  last?: unknown;
}

/** 单条崩溃/异常证据：what / where / when / why + 崩溃瞬间其它 probe 的相关快照。 */
export interface RuntimeDiagnosticEntry {
  what: string;
  where?: string;
  componentStack?: string;
  at: number;
  t: number;
  kind: "error" | "unhandledrejection" | "react";
  source: string;
  correlation: Record<string, ProbeCorrelation>;
}

type RuntimeDiagnosticsWindow = Window & {
  __zcodeRuntimeErrorsE2E?: RuntimeDiagnosticEntry[];
  __zcodeRuntimeCaptureInstalled?: boolean;
  __zcodeDiag?: { dump: () => Record<string, unknown> };
};

/** 错误环形缓冲上限。 */
const MAX_ERROR_ENTRIES = 40;
/** message/stack/componentStack 落盘前各自的上限（与 ARMS 路径同口径）。 */
const MAX_MESSAGE_CHARS = 500;
const MAX_STACK_CHARS = 4000;

const ERRORS_KEY = "__zcodeRuntimeErrorsE2E";

/**
 * 崩溃时需要一并快照的同类 probe 环（label → window key）。
 * dump() 聚合返回它们的全量；崩溃关联只取计数 + 尾条。
 */
const DIAG_PROBES: Record<string, string> = {
  errors: ERRORS_KEY,
  commands: "__zcodeV4CommandLatencyE2E",
  acks: "__zcodeV4CommandAcksE2E",
  interactions: "__zcodeInteractionDiagE2E",
  gaps: "__zcodeInteractionGapE2E",
  projectionTrace: "__zcodeInteractionProjectionTraceE2E",
  uiInteraction: "__zcodeUiInteractionTraceE2E",
  armsEvents: "__zcodeArmsCustomEventsE2E",
};

/** 崩溃瞬间的其它 probe 快照；排除 errors 自身（此刻当前错误尚未入环）。 */
function buildCorrelation(): Record<string, ProbeCorrelation> {
  const snapshot: Record<string, ProbeCorrelation> = {};
  for (const [label, key] of Object.entries(DIAG_PROBES)) {
    if (label === "errors") continue;
    const ring = readRing<unknown>(() => window, key);
    snapshot[label] = {
      count: ring.length,
      ...(ring.length > 0 ? { last: ring[ring.length - 1] } : {}),
    };
  }
  return snapshot;
}

/** 单调钟；performance 缺失（Node/测试）时退回 Date.now()。 */
function monotonicNow(): number {
  return typeof performance !== "undefined" && typeof performance.now === "function"
    ? performance.now()
    : Date.now();
}

/** 把任意抛出值归一成可读字符串（不抛）。 */
function describeThrown(value: unknown): string {
  if (value instanceof Error) return value.message;
  if (typeof value === "string") return value;
  try {
    return JSON.stringify(value) ?? String(value);
  } catch {
    return String(value);
  }
}

function pushErrorEntry(entry: RuntimeDiagnosticEntry): void {
  pushToRing(() => window, ERRORS_KEY, entry, MAX_ERROR_ENTRIES);
}

/**
 * 采集一条崩溃/异常证据。所有捕获路径（全局 error / unhandledrejection / React 边界）
 * 都收口到这里；函数体整体 try/catch——诊断自身抛错绝不反噬调用方。
 */
function captureException(
  thrown: unknown,
  options: {
    kind: RuntimeDiagnosticEntry["kind"];
    source: string;
    componentStack?: string | null;
  },
): void {
  try {
    const where =
      thrown instanceof Error && typeof thrown.stack === "string"
        ? redactTelemetryText(thrown.stack, { maxLength: MAX_STACK_CHARS })
        : undefined;
    const componentStack = options.componentStack
      ? redactTelemetryText(options.componentStack, { maxLength: MAX_STACK_CHARS })
      : undefined;
    pushErrorEntry({
      what: redactTelemetryText(describeThrown(thrown), { maxLength: MAX_MESSAGE_CHARS }),
      ...(where ? { where } : {}),
      ...(componentStack ? { componentStack } : {}),
      at: Date.now(),
      t: monotonicNow(),
      kind: options.kind,
      source: options.source,
      // 崩溃瞬间把其它 probe 的最近状态一并钉进本条，回答「崩溃前应用在做什么」。
      correlation: buildCorrelation(),
    });
  } catch {
    // 采集失败绝不外抛——诊断不能成为新的崩溃源。
  }
}

/**
 * React 错误边界回调入口：ErrorBoundary 在现有 ARMS 转发之外，额外调这里把崩溃
 * 本地留档。不改 fallback 渲染行为。
 */
export function captureReactError(
  error: unknown,
  info: { componentStack?: string | null; scope?: string },
): void {
  captureException(error, {
    kind: "react",
    source: info.scope ? `react-error-boundary:${info.scope}` : "react-error-boundary",
    componentStack: info.componentStack ?? null,
  });
}

/**
 * 安装全局崩溃/异常捕获 + `window.__zcodeDiag` 聚合查询面。幂等；import 副作用调用。
 */
export function installRuntimeCapture(): void {
  if (typeof window === "undefined") return;
  const host = window as RuntimeDiagnosticsWindow;
  if (host.__zcodeRuntimeCaptureInstalled) return;
  host.__zcodeRuntimeCaptureInstalled = true;

  // uncaught 同步异常与资源加载错误。
  window.addEventListener("error", (event) => {
    captureException(event.error ?? event.message, {
      kind: "error",
      source: event.filename ? `window.error:${event.filename}` : "window.error",
    });
  });

  // 未处理的 Promise 拒绝。
  window.addEventListener("unhandledrejection", (event) => {
    captureException(event.reason, { kind: "unhandledrejection", source: "unhandledrejection" });
  });

  // 统一查询面：一次拿到所有 probe 环 + 错误环 + 命令延迟环。
  host.__zcodeDiag = {
    dump: () => {
      const out: Record<string, unknown> = {};
      for (const [label, key] of Object.entries(DIAG_PROBES)) {
        out[label] = [...readRing<unknown>(() => window, key)];
      }
      return out;
    },
  };
}

// import 副作用安装（须早于 createRoot），与 uiInteractionTrace 同法。
installRuntimeCapture();
