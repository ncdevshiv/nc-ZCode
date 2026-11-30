/**
 * v4 命令 ack 可观测性：生产构建下 renderer 日志整体关闭（见 ui/logger.ts），
 * e2e/现场排查需要一个可 probe 的收口。这里把每条命令的 ack 摘要写进 window 上的
 * 有界环形缓冲（与 __zcodeSessionStoreE2E 同口径的调试面），不含消息正文等重 payload。
 */
interface V4CommandAckSummary {
  type: string;
  status: string;
  reasonCode?: string;
  revisionAtDecision?: number;
  at: number;
}

import { pushToRing } from "@/diagnostics/ringBuffer.js";

const MAX_ACK_ENTRIES = 50;

export function recordV4CommandAck(summary: V4CommandAckSummary): void {
  // 环形裁剪口径收口到共享 helper（DRY）：上限/裁剪逻辑唯一，杜绝各 probe 漂移。
  pushToRing(() => window, "__zcodeV4CommandAcksE2E", summary, MAX_ACK_ENTRIES);
}
