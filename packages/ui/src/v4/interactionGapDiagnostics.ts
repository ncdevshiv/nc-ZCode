/**
 * v4 交互 ghost 的「断档丢弃 → recovery 收敛」可观测性。
 *
 * 幽灵确认框的根因链路是：host 发出的权威 `pendingInteractions` 清理帧
 * （state.updated）在客户端 `applyFrame` 里因序列断档/迟到被丢弃，随后触发的
 * same-sub recovery 未必能重放该清理（resume 只补 base 之后的 delta）。要把这条链路
 * 在现场 probe 出来，需要在两个丢弃分支和 recovery 生命周期上埋点。
 *
 * 与 `interactionDesyncDiagnostics` / `commandAckObservability` 同口径：生产 renderer
 * 日志关闭（ui/logger.ts），这里把摘要写进 window 上的有界环形缓冲，只存序列号 /
 * 阶段 / 布尔，不含消息正文等重 payload。惰性 `??=` 初始化，常开、无构建开关。
 */
export type InteractionGapPhase =
  /** 迟到/重复帧：frame.toSeq <= snapshot.seq，静默丢弃。 */
  | "late-drop"
  /** 断档帧：frame.fromSeq !== snapshot.seq，丢弃并请求 recovery。 */
  | "gap-drop"
  /** 已请求 same-sub recovery。 */
  | "recovery-requested"
  /** recovery resync ACK 到达，记录裁决出的 mode（resume/snapshot）。 */
  | "recovery-ack"
  /** recovery 收口。 */
  | "recovery-settled"
  /**
   * resolveInteraction 已 ack 但 interactionId 在宽限期后仍在 pendingInteractions
   * （幽灵），store watchdog 升级为强制 snapshot 收敛。
   */
  | "reconcile-escalate"
  /** click→ACK→权威清场全链路耗时落点（端到端延迟记录）。 */
  | "interaction-latency";

export interface V4InteractionGapSummary {
  phase: InteractionGapPhase;
  /** 会话 topic（含 sessionId），用于与其它 probe 关联。 */
  topic: string;
  /** interaction-latency 阶段：被追踪的交互 id（其它阶段为空）。 */
  interactionId?: string;
  /** interaction-latency 阶段：所属 session（其它阶段从 topic 读取）。 */
  sessionId?: string;
  /** 被丢弃/触发 recovery 的帧区间 [fromSeq, toSeq]；recovery 阶段可为空。 */
  frameFromSeq?: number;
  frameToSeq?: number;
  /** 丢弃时刻本地投影的 seq 水位。 */
  snapshotSeq?: number;
  /** 被丢弃的帧是否携带 pendingInteractions 变更（gap/late-drop 阶段）。 */
  carriesPendingInteractions?: boolean;
  /** recovery resync 裁决的续传模式（recovery-ack 阶段）。 */
  recoveryMode?: string | null;
  /** interaction-latency 阶段：端到端耗时记录的四个时间戳/单调钟耗时。 */
  clickAt?: number;
  ackAt?: number;
  clearAt?: number;
  totalMs?: number;
  at: number;
}

import { pushToRing } from "@/diagnostics/ringBuffer.js";

const MAX_GAP_ENTRIES = 60;

export function recordInteractionGap(summary: V4InteractionGapSummary): void {
  // 环形裁剪口径收口到共享 helper（DRY）：上限/裁剪逻辑唯一。
  pushToRing(() => window, "__zcodeInteractionGapE2E", summary, MAX_GAP_ENTRIES);
}

/**
 * 端到端耗时记录：click(t0) → resolve ACK → 权威 pendingInteractions 清场落地。
 * 复用已注册进 window.__zcodeDiag.dump() 的 gap ring（interaction-latency 阶段），
 * 不新建未注册的 window 键、不新增 console/遥测。空闲零成本，不携带答案正文。
 */
export interface V4InteractionLatencyRecord {
  interactionId: string;
  sessionId: string;
  clickAt: number;
  ackAt: number;
  clearAt: number;
  totalMs: number;
}

export function recordInteractionLatency(record: V4InteractionLatencyRecord): void {
  recordInteractionGap({
    phase: "interaction-latency",
    topic: `interaction:${record.sessionId}`,
    ...record,
    at: record.clearAt,
  });
}
