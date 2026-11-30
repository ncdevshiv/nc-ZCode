/**
 * v4 命令延迟可观测性：把「延迟 / 卡死」证据落到 window 有界环形缓冲。
 *
 * 背景：既有 commandAckObservability 记录的是 ack 决策摘要（不含往返耗时），无法回答
 * 「这条命令是不是慢/卡住了」。本模块在稳定 transport 身份（ReplaceableConversationTransport）
 * 的唯一 sendCommand 收口处包一层计时，记录每条命令的往返耗时，并对超过阈值的命令打
 * slow 标记；对超时仍未返回的命令记一条 stuck 证据——这样「延迟」和「彻底卡死」都有据可查。
 *
 * 设计契约：常数级有界写入；不含消息正文；rejected 时脱敏后记原因再原样 rethrow，
 * 绝不吞掉命令失败。envelope 形状按 best-effort 读取（type/commandId），不与具体
 * CommandEnvelope 结构耦合。
 */
import { redactTelemetryText } from "@zcode/shared";
import { getMsSinceLastInteraction } from "@/v4/uiInteractionTrace.js";
import { pushToRing } from "./ringBuffer.js";

/** 单条命令延迟证据。 */
export interface V4CommandLatency {
  type: string;
  commandId?: string;
  /** 往返耗时（ms）。stuck 条目为触发阈值时刻的耗时。 */
  roundTripMs: number;
  /** 距上次按钮/键交互的毫秒数（click→send 这段 handler/渲染开销）。从未交互则缺省。 */
  clickLatencyMs?: number;
  /** roundTripMs > SLOW_COMMAND_MS。 */
  slow: boolean;
  /** 是否已正常 resolve（stuck 卡死条目为 false）。 */
  ok: boolean;
  /** 超时未返回（stuck）标记。 */
  stuck?: boolean;
  /** rejected 时脱敏后的原因。 */
  error?: string;
  /** 发起时刻（wall clock + monotonic）。 */
  at: number;
  t: number;
}

const MAX_LATENCY_ENTRIES = 100;
/** resolve 后视为「慢」的阈值（ms）。 */
const SLOW_COMMAND_MS = 5_000;
/** 超过该阈值仍未返回则记一条 stuck 证据（ms）。 */
const STUCK_COMMAND_MS = 15_000;

type V4LatencyDebugWindow = Window & {
  __zcodeV4CommandLatencyE2E?: V4CommandLatency[];
};

const LATENCY_KEY = "__zcodeV4CommandLatencyE2E";

/** 单调钟；performance 缺失时退回 Date.now()。 */
function monotonicNow(): number {
  return typeof performance !== "undefined" && typeof performance.now === "function"
    ? performance.now()
    : Date.now();
}

/** 从 envelope 上 best-effort 读取字符串字段（不依赖具体 CommandEnvelope 结构）。 */
function readStringField(value: unknown, key: string): string | undefined {
  if (!value || typeof value !== "object") return undefined;
  const field = (value as Record<string, unknown>)[key];
  return typeof field === "string" ? field : undefined;
}

/**
 * 包装一次命令发送，记录往返耗时；超时未返回记 stuck，rejected 脱敏记原因后原样 rethrow。
 * 调用方（transport 收口）只需 `return recordCommandLatency(envelope, () => inner.sendCommand(envelope))`。
 */
export function recordCommandLatency<T>(
  envelope: unknown,
  send: () => Promise<T>,
): Promise<T> {
  if (typeof window === "undefined") return send();

  const type = readStringField(envelope, "type") ?? "unknown";
  const commandId = readStringField(envelope, "commandId");
  const startedAt = Date.now();
  const startT = monotonicNow();

  // 卡死探测：阈值内未 settle 就先钉一条 stuck 证据（命令最终返回后再补一条终态）。
  let stuckTimer: ReturnType<typeof setTimeout> | null = setTimeout(() => {
    stuckTimer = null;
    pushToRing(() => window, LATENCY_KEY, {
      type,
      ...(commandId ? { commandId } : {}),
      roundTripMs: Date.now() - startedAt,
      slow: true,
      ok: false,
      stuck: true,
      at: startedAt,
      t: startT,
    } satisfies V4CommandLatency, MAX_LATENCY_ENTRIES);
  }, STUCK_COMMAND_MS);

  const finish = (ok: boolean, error?: string): void => {
    if (stuckTimer !== null) {
      clearTimeout(stuckTimer);
      stuckTimer = null;
    }
    const roundTripMs = Date.now() - startedAt;
    // click→send 这段延迟：从上次交互目标到现在，归因 handler/渲染开销。
    const sinceInteraction = getMsSinceLastInteraction();
    pushToRing(() => window, LATENCY_KEY, {
      type,
      ...(commandId ? { commandId } : {}),
      roundTripMs,
      ...(sinceInteraction !== null ? { clickLatencyMs: sinceInteraction } : {}),
      slow: roundTripMs > SLOW_COMMAND_MS,
      ok,
      ...(error ? { error } : {}),
      at: startedAt,
      t: startT,
    } satisfies V4CommandLatency, MAX_LATENCY_ENTRIES);
  };

  return send().then(
    (value) => {
      finish(true);
      return value;
    },
    (thrown) => {
      const message =
        thrown instanceof Error ? thrown.message : redactTelemetryText(String(thrown), { maxLength: 300 });
      finish(false, redactTelemetryText(message, { maxLength: 300 }));
      throw thrown;
    },
  );
}
