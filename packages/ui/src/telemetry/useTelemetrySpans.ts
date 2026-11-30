/**
 * useTelemetrySpans —— v4/telemetry/spans 轮询 hook（plan W4-rest）。
 *
 * 把 host 的有界 span 环与实时告警暴露给 UI：点击→结果链（traceId 过滤）、
 * 慢调用与失败告警、丢弃计数。只读、无状态；轮询间隔可关（enabled=false 时不发起请求）。
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { V4TelemetrySpansResult } from "@zcode/shared/zcode-protocol-v4";
import { useServices } from "@/hooks/useServices.js";

export interface UseTelemetrySpansOptions {
  /** Poll interval in ms; 0 disables the timer (manual refresh only). */
  pollMs?: number;
  /** Narrow to one click→result chain. */
  traceId?: string | null;
  /** Master switch; default true. */
  enabled?: boolean;
  /** Span page size (host clamps to 1..=2000, default 200). */
  limit?: number;
  /** Alert page size (host clamps to 1..=1000, default 100). */
  alertLimit?: number;
}

export interface TelemetrySpansState {
  data: V4TelemetrySpansResult | null;
  loading: boolean;
  error: string | null;
  refresh: () => Promise<void>;
}

const DEFAULT_POLL_MS = 5_000;
const DEFAULT_LIMIT = 200;
const DEFAULT_ALERT_LIMIT = 100;

export function useTelemetrySpans({
  pollMs = DEFAULT_POLL_MS,
  traceId = null,
  enabled = true,
  limit = DEFAULT_LIMIT,
  alertLimit = DEFAULT_ALERT_LIMIT,
}: UseTelemetrySpansOptions = {}): TelemetrySpansState {
  const { zcodeAgentService } = useServices();
  const [data, setData] = useState<V4TelemetrySpansResult | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // 最新一次请求的代际：慢响应返回时若已过期则丢弃，避免旧数据覆盖新数据。
  const requestSeqRef = useRef(0);
  const disposedRef = useRef(false);

  const refresh = useCallback(async () => {
    if (!enabled) return;
    const requestId = ++requestSeqRef.current;
    setLoading(true);
    try {
      const result = await zcodeAgentService.queryTelemetrySpans({
        limit,
        alertLimit,
        ...(traceId ? { traceId } : {}),
      });
      if (disposedRef.current || requestId !== requestSeqRef.current) return;
      setData(result);
      setError(null);
    } catch (err) {
      if (disposedRef.current || requestId !== requestSeqRef.current) return;
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      if (!disposedRef.current && requestId === requestSeqRef.current) {
        setLoading(false);
      }
    }
  }, [alertLimit, enabled, limit, traceId, zcodeAgentService]);

  useEffect(() => {
    disposedRef.current = false;
    if (!enabled) {
      setLoading(false);
      return;
    }
    void refresh();
    if (pollMs <= 0) {
      return () => {
        disposedRef.current = true;
      };
    }
    const timer = window.setInterval(() => {
      void refresh();
    }, pollMs);
    return () => {
      disposedRef.current = true;
      window.clearInterval(timer);
    };
  }, [enabled, pollMs, refresh]);

  // traceId 变化时立即重查，不等下一个轮询周期。
  useEffect(() => {
    if (enabled) void refresh();
  }, [traceId, enabled, refresh]);

  return useMemo(
    () => ({ data, loading, error, refresh }),
    [data, error, loading, refresh],
  );
}
