/**
 * 交互投影变化埋点（ghost-confirm 排查）：把每次 pendingInteractions 的增删记进 window
 * 上的有界环形缓冲。幽灵确认框的本质是「客户端 pendingInteractions 里有一个 host registry
 * 根本没有的 interaction」，这条埋点负责回答：**这个 id 是哪一刻、经由 snapshot 全量替换还是
 * delta 增量、被谁加进来/为什么没被清掉**。
 *
 * 性能：调用方先用引用比较守卫（pendingInteractions 数组引用没变就直接返回），真正进来才做
 * 一次 O(n) 的 id 集合 diff（n = 待处理交互数，通常 0~2）。无 React 重渲染、无 JSON 序列化。
 */

/** 单条投影变化。t 为 performance.now() 毫秒。 */
export interface InteractionProjectionEvent {
  t: number;
  /** 触发来源：snapshot=整帧全量替换；deltas=增量应用 */
  source: "snapshot" | "deltas";
  sessionId: string | null;
  /** 本次被移除的 interactionId（host 清场） */
  removed: string[];
  /** 本次新增的 interactionId（含幽灵被重新加回的关键信号） */
  added: string[];
  /** 变化后的全部 pending id（顺序保持） */
  all: string[];
}

import { pushToRing } from "@/diagnostics/ringBuffer.js";

const MAX_PROJECTION_EVENTS = 120;

type ProjectionTraceWindow = Window & {
  __zcodeInteractionProjectionTraceE2E?: InteractionProjectionEvent[];
  __zcodeUiTraceDisable?: boolean;
};

function pendingIds(
  pending: ReadonlyArray<{ interactionId: string }> | null | undefined,
): string[] {
  return (pending ?? []).map((item) => item.interactionId);
}

/**
 * 记录一次 pendingInteractions 变化。调用方必须先用引用比较守卫，避免每帧都做 diff。
 * @param prev 变化前的 snapshot（可 null）
 * @param next 变化后的 snapshot（可 null）
 */
export function tracePendingInteractionsChange(
  prev: { sessionId?: string; pendingInteractions?: ReadonlyArray<{ interactionId: string }> } | null,
  next: { sessionId?: string; pendingInteractions?: ReadonlyArray<{ interactionId: string }> } | null,
  source: "snapshot" | "deltas",
): void {
  if (typeof window === "undefined") return;
  const host = window as ProjectionTraceWindow;
  if (host.__zcodeUiTraceDisable) return;
  const before = pendingIds(prev?.pendingInteractions);
  const after = pendingIds(next?.pendingInteractions);
  const beforeSet = new Set(before);
  const afterSet = new Set(after);
  const removed = before.filter((id) => !afterSet.has(id));
  const added = after.filter((id) => !beforeSet.has(id));
  // 没有任何 id 增删就不记录（同一列表引用变化但内容相同，属噪声）。
  if (removed.length === 0 && added.length === 0) return;
  pushToRing(() => window, "__zcodeInteractionProjectionTraceE2E", {
    t: performance.now(),
    source,
    sessionId: next?.sessionId ?? prev?.sessionId ?? null,
    removed,
    added,
    all: after,
  }, MAX_PROJECTION_EVENTS);
}
