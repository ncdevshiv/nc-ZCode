import { useCallback, useEffect, useRef } from "react";
import type { ConversationSnapshot } from "@zcode/shared/zcode-protocol-v4";
import {
  pendingInteractionIds,
  recordInteractionDesync,
} from "@/v4/interactionDesyncDiagnostics.js";
import { recordInteractionLatency } from "@/v4/interactionGapDiagnostics.js";

/**
 * 单个「已 ACK、待权威清场」交互的追踪槽。
 * 缺陷 E：旧实现用单槽 justResolvedRef，两个相邻交互的 ACK 会互相覆盖，
 * 前一个的 click→clear 耗时永远丢失。改为按 interactionId 建 Map，多交互并存不互相踩踏。
 */
interface PendingAckRecord {
  interactionId: string;
  clickAt: number;
  ackAt: number;
  t0Perf: number;
  resolveLatencyMs: number;
}

/**
 * 「ghost-confirm」失同步探针 hook：把 resolve ack 与权威投影的对账追踪从弹窗组件里抽离。
 *
 * 两种时序口径并存：
 * - `at` / `Date.now()`：墙钟，用于与后端日志对齐。
 * - `t0Perf` / `performance.now()`：单调钟，与全页 UI 交互埋点（`__zcodeUiInteractionTraceE2E`）
 *   同钟，可相减求 click→ack→dialog-clear 端到端耗时（resolveLatencyMs / clearLatencyMs）。
 *
 * 埋点全程只写 window 环形缓冲，O(1)、不触发 React 重渲染，生产默认开启。
 */
export function useInteractionDesyncProbe(
  sessionId: string,
  currentSnapshot: ConversationSnapshot | null,
): {
  noteResolveAck: (
    interactionId: string,
    ackStatus: string,
    t0Perf: number,
    resolveLatencyMs: number,
    accepted: boolean,
    clickAt: number,
  ) => void;
} {
  // 记录所有「已 ACK、待权威清场」的交互；权威列表不再含该 id 时逐条释放。
  const pendingAcksRef = useRef<Map<string, PendingAckRecord>>(new Map());

  const noteResolveAck = useCallback(
    (
      interactionId: string,
      ackStatus: string,
      t0Perf: number,
      resolveLatencyMs: number,
      accepted: boolean,
      clickAt: number,
    ) => {
      const resolvedAt = Date.now();
      const pendingIds = pendingInteractionIds(currentSnapshot?.pendingInteractions);
      if (accepted) {
        if (!pendingIds.includes(interactionId)) {
          // 快路径：ACK 前权威清场已落地（同 FIFO 帧先于 ACK 被对账），立即记全链路并释放，
          // 不必等 effect；缺陷 E 的多交互场景也不会残留旧槽。
          const clearPerf = performance.now();
          recordInteractionDesync({
            interactionId,
            sessionId,
            phase: "projection-cleared",
            pendingIdsAfter: pendingIds,
            projectedSessionId: currentSnapshot?.sessionId ?? null,
            clearLatencyMs: clearPerf - t0Perf,
            t0Perf,
            at: resolvedAt,
          });
          recordInteractionLatency({
            interactionId,
            sessionId,
            clickAt,
            ackAt: resolvedAt,
            clearAt: resolvedAt,
            totalMs: clearPerf - t0Perf,
          });
          pendingAcksRef.current.delete(interactionId);
        } else {
          pendingAcksRef.current.set(interactionId, {
            interactionId,
            clickAt,
            ackAt: resolvedAt,
            t0Perf,
            resolveLatencyMs,
          });
        }
      } else {
        // 被拒/失败不会带来权威清场，释放该 id 的追踪，避免误报与无界驻留。
        pendingAcksRef.current.delete(interactionId);
      }
      recordInteractionDesync({
        interactionId,
        sessionId,
        phase: "resolve-ack",
        resolveAckStatus: ackStatus,
        pendingIdsAfter: pendingIds,
        projectedSessionId: currentSnapshot?.sessionId ?? null,
        resolveLatencyMs,
        t0Perf,
        at: resolvedAt,
      });
    },
    [sessionId, currentSnapshot],
  );

  // 投影 effect：每次权威 pending 列表变化时，对账所有在途 ACK。
  // - 权威已清掉该 id → projection-cleared（happy path），记端到端耗时并释放追踪。
  // - 相等但仍残留 → re-seed（host 清空后又有 frame / registry 把 id 加回），继续等待 watchdog。
  useEffect(() => {
    if (pendingAcksRef.current.size === 0) return;
    const pendingIds = pendingInteractionIds(currentSnapshot?.pendingInteractions);
    const nowWall = Date.now();
    const nowPerf = performance.now();
    for (const [interactionId, record] of pendingAcksRef.current) {
      if (pendingIds.includes(interactionId)) {
        recordInteractionDesync({
          interactionId,
          sessionId,
          phase: "projection-still-present",
          pendingIdsAfter: pendingIds,
          projectedSessionId: currentSnapshot?.sessionId ?? null,
          t0Perf: record.t0Perf,
          at: nowWall,
        });
        continue;
      }
      // 权威列表已清掉该 id：记总耗时（从 click 的单调钟起算），写延迟 ring 后释放。
      recordInteractionDesync({
        interactionId,
        sessionId,
        phase: "projection-cleared",
        pendingIdsAfter: pendingIds,
        projectedSessionId: currentSnapshot?.sessionId ?? null,
        clearLatencyMs: nowPerf - record.t0Perf,
        t0Perf: record.t0Perf,
        at: nowWall,
      });
      recordInteractionLatency({
        interactionId,
        sessionId,
        clickAt: record.clickAt,
        ackAt: record.ackAt,
        clearAt: nowWall,
        totalMs: nowPerf - record.t0Perf,
      });
      pendingAcksRef.current.delete(interactionId);
    }
  }, [currentSnapshot, sessionId]);

  return { noteResolveAck };
}
