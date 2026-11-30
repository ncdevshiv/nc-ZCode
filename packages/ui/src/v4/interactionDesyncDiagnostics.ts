/**
 * v4 交互投影失同步（ghost dialog）可观测性：生产构建下 renderer 日志整体关闭
 * （见 ui/logger.ts），而幽灵确认框的现场排查需要把「点击 Confirm → 收到 ack →
 * 权威 pendingInteractions 是否清掉该 id」这条链路 probe 出来。这里把每次投影的
 * 关键摘要写进 window 上的有界环形缓冲（与 __zcodeV4CommandAcksE2E 同口径的调试面），
 * 只存 id / 状态 / 阶段，不含消息正文等重 payload。
 *
 * 单个 desync 信号即可区分两种根因：
 *  - session-mismatch：弹窗的 sessionId ≠ 投影所属 session（frame 没落到当前 session）。
 *  - re-seed：host 清空后又有 frame / registry 把同一 id 重新加回。
 */
export type InteractionDesyncPhase =
  | "resolve-ack"
  | "projection-still-present"
  | "projection-cleared";

export interface V4InteractionDiagSummary {
  /** 交互 id（可能为 null，表示本次只记录 pending 列表快照） */
  interactionId: string | null;
  sessionId: string | null;
  phase: InteractionDesyncPhase;
  /** resolve 命令的 ack 状态（仅 resolve-ack 阶段） */
  resolveAckStatus?: string;
  /** ack 之后权威 pending 列表里的全部 id（用于比对 ghost 是否残留） */
  pendingIdsAfter: string[];
  /** 弹窗当前用于投影的 session id（与 sessionId 不同即命中 session-mismatch） */
  projectedSessionId?: string | null;
  /** resolveInteraction 发出到收到 ack 的耗时（performance.now 口径，ms） */
  resolveLatencyMs?: number;
  /** resolveInteraction 调入时刻（performance.now 口径；与 UI 交互埋点同钟，可相减求 click→ack 总耗时） */
  t0Perf?: number;
  /** 从 resolve 调入到权威 pending 列表清掉该 id 的总耗时（performance.now 口径，ms） */
  clearLatencyMs?: number;
  at: number;
}

import { pushToRing } from "@/diagnostics/ringBuffer.js";

const MAX_DIAG_ENTRIES = 50;

export function recordInteractionDesync(summary: V4InteractionDiagSummary): void {
  // 环形裁剪口径收口到共享 helper（DRY）。
  pushToRing(() => window, "__zcodeInteractionDiagE2E", summary, MAX_DIAG_ENTRIES);
}

/** 便捷构造：从 pendingInteractions 列表抽出 id 列表（顺序保持；字段名是 interactionId） */
export function pendingInteractionIds(
  pending: ReadonlyArray<{ interactionId: string }> | null | undefined,
): string[] {
  return (pending ?? []).map((item) => item.interactionId);
}
